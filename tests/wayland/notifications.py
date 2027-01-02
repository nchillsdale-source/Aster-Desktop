"""Exercise the production notification service with the real nested launcher.

Run scripts/test-wayland --cosmic notifications. The disposable KWin session
and its child COSMIC compositor each have a private bus. Only Aster's verified
unique owner on the inner bus receives a synthetic notification. No user
profile, login bus or real input device is present inside the fixture.
"""
import os
from pathlib import Path
import signal
import subprocess
import time

from gi.repository import Gio, GLib
from PIL import Image, ImageChops

OUT = Path("/case/results")
RUNTIME = Path("/case/fixture/runtime")
PULSE = RUNTIME / "shift"
ROOT = Path("/case/test app")
SHELL = ROOT / "dist/aster-desktop"
SERVICE = "org.freedesktop.Notifications"
OBJECT = "/org/freedesktop/Notifications"
DAEMON = "org.freedesktop.DBus"
SHELL_NAME = "io.asterdesktop.Shell"


def check_sandbox():
    expected = {
        "HOME": "/case/fixture/home",
        "XDG_CONFIG_HOME": "/case/fixture/config",
        "XDG_RUNTIME_DIR": str(RUNTIME),
        "WAYLAND_DISPLAY": "wayland-aster",
        "ASTER_TEST_COMPOSITOR": "cosmic",
        "ASTER_TEST_OUTPUT": str(OUT),
        "ASTER_TEST_PULSE": str(PULSE),
        "ASTER_PRIVATE_TRAY_TEST": "1",
    }
    if (any(os.environ.get(k) != v for k, v in expected.items())
            or not (RUNTIME / "wayland-aster").is_socket() or not PULSE.is_fifo()):
        raise SystemExit("Use scripts/test-wayland --cosmic notifications")


def connect(address):
    flags = Gio.DBusConnectionFlags
    return Gio.DBusConnection.new_for_address_sync(
        address, flags.AUTHENTICATION_CLIENT | flags.MESSAGE_BUS_CONNECTION, None, None)


def call(bus, destination, path, interface, method, params=None):
    return bus.call_sync(destination, path, interface, method, params, None,
                         Gio.DBusCallFlags.NO_AUTO_START, 2000, None).unpack()


def daemon(bus, method, name=None):
    params = GLib.Variant("(s)", (name,)) if name else None
    return call(bus, DAEMON, "/org/freedesktop/DBus", DAEMON, method, params)[0]


def owner(bus, name):
    if daemon(bus, "NameHasOwner", name):
        return daemon(bus, "GetNameOwner", name)
    return None


def until(probe, description):
    deadline = time.monotonic() + 9
    context = GLib.MainContext.default()
    while time.monotonic() < deadline:
        while context.pending():
            context.iteration(False)
        result = probe()
        if result:
            return result
        time.sleep(0.04)
    raise AssertionError(f"Timed out waiting for {description}")


def nested_child():
    # The private PID namespace contains only this test. Select the exact
    # release executable and read its startup environment, never logging it.
    for path in Path("/proc").glob("[0-9]*/exe"):
        try:
            if path.readlink() != SHELL:
                continue
            fields = (path.parent / "environ").read_bytes().split(b"\0")
        except FileNotFoundError:
            continue
        child = dict(field.split(b"=", 1) for field in fields if b"=" in field)
        address = child[b"DBUS_SESSION_BUS_ADDRESS"]
        assert child[b"ASTER_PRIVATE_BUS"] == address
        assert address != os.environb[b"DBUS_SESSION_BUS_ADDRESS"]
        runtime = Path(os.fsdecode(child[b"XDG_RUNTIME_DIR"]))
        assert runtime.parent == RUNTIME and runtime.name.startswith("aster.")
        assert (runtime / os.fsdecode(child[b"WAYLAND_DISPLAY"])).is_socket()
        return int(path.parent.name), address.decode()


def step(key, pause=0.12):
    PULSE.write_bytes(key.encode())
    time.sleep(pause)


def click(key):
    step(key)
    step("b")
    step("u")
    step("0", 0.4)


def capture(name):
    # A GTK tree snapshot would miss the separate banner and taskbar layers.
    path = OUT / f"cosmic-inbox-{name}.png"
    path.unlink(missing_ok=True)
    subprocess.run(["spectacle", "-b", "-f", "-n", "-o", path], timeout=6,
                   check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    with Image.open(path) as image:
        assert image.size == (1600, 1000), image.size
        return image.convert("RGB")


def changed(a, b, box):
    diff = ImageChops.difference(a.crop(box), b.crop(box)).convert("L")
    return sum(diff.histogram()[12:])


def checkbox(image):
    # The inbox now follows its content height. On the 1600 x 1000 seat
    # the title bar moves up with additional rows and wrapped status text.
    # Locate its white close glyph against the dark header.
    pixels = image.load()
    glyph = [y for y in range(674, 800) for x in range(1549, 1558)
             if min(pixels[x, y]) > 180 and max(pixels[1541, y]) < 100]
    assert 8 <= len(glyph) <= 120, "no distinct inbox close button"
    assert max(glyph) - min(glyph) < 15, "ambiguous inbox title bar"
    y = (max(glyph) + min(glyph) + 1) // 2 + 39
    return (1064, y - 10, 1084, y + 10)


def toggle_dnd(image):
    x, y, _, _ = checkbox(image)
    (RUNTIME / "aster-window-point").write_text(f"{x + 10} {y + 10}")
    click(":")


def dnd_difference(a, b):
    return changed(a.crop(checkbox(a)), b.crop(checkbox(b)), (0, 0, 20, 20))


def dismiss(image):
    # The first row stays near the taskbar in the single-message fixture.
    # Locate its light dismiss glyph in the card's right margin.
    pixels = image.load()
    glyph = [(x, y) for y in range(811, 886) for x in range(1534, 1555)
             if min(pixels[x, y]) > 180]
    assert 8 <= len(glyph) <= 120, "no distinct dismiss button in the first row"
    xs, ys = zip(*glyph)
    x = (min(xs) + max(xs)) // 2
    y = (min(ys) + max(ys)) // 2
    (RUNTIME / "aster-window-point").write_text(f"{x} {y}")
    click(":")


def unread(image):
    # The small apricot dot occupies the top-right corner of the bell. No
    # other tray tool has that color in a fresh profile with an empty Trash.
    pixels = image.load()
    count = 0
    for y in range(953, 975):
        for x in range(1410, 1465):
            r, g, b = pixels[x, y]
            if r > 220 and 143 < g < 208 and b < 166:
                count += 1
    return count >= 9


def exercise(bus, pid):
    server = until(lambda: owner(bus, SERVICE), "Aster's notification service")
    assert daemon(bus, "GetConnectionUnixProcessID", server) == pid
    assert daemon(bus, "GetConnectionUnixProcessID", SHELL_NAME) == pid
    assert not owner(bus, "org.kde.KWin")
    assert call(bus, server, OBJECT, SERVICE, "GetServerInformation")[0] == "Aster Desktop"
    closed = []
    bus.signal_subscribe(server, SERVICE, "NotificationClosed", OBJECT, None,
                         Gio.DBusSignalFlags.NONE,
                         lambda *args: closed.append(args[5].unpack()))

    def notify(title, body):
        args = ("Example Studio", 0, "", title, body, [], {}, 0)
        params = GLib.Variant("(susssasa{sv}i)", args)
        (ident,) = call(bus, server, OBJECT, SERVICE, "Notify", params)
        assert ident > 0
        return ident

    step("0", 1.25)
    before = capture("desktop")
    assert not unread(before)
    first = notify("Training finished", "All 12 epochs completed. Validation results are ready.")
    time.sleep(0.5)
    banner = capture("banner")
    top = (1130, 8, 1596, 154)
    bottom = (1130, 778, 1596, 941)
    popup = (1038, 400, 1594, 936)
    assert unread(banner), "no unread badge"
    assert changed(before, banner, bottom) > 12000, "banner missing above bottom taskbar"
    assert changed(before, banner, top) < 60, "banner on wrong panel edge"
    step("^", 0.6)  # Ctrl+Alt+N starts on Notifications for unread alerts.
    inbox = capture("open")
    assert changed(before, inbox, popup) > 95000, "inbox did not open"
    assert not unread(inbox), "opening the inbox did not clear the unread badge"
    assert changed(before, inbox, top) < 60, "unexpected overlay above the inbox"
    toggle_dnd(inbox)
    quiet = capture("dnd")
    message = (1062, 820, 1569, 912)
    assert dnd_difference(inbox, quiet) > 60, "DND did not toggle"
    dismiss(quiet)
    until(lambda: (first, 2) in closed, "a user dismissal for the first message")
    empty = capture("dismissed")
    step("^", 0.45)
    second = notify("Report exported", "See the latest comparison in reports/summary.csv.")
    assert second != first
    time.sleep(0.55)
    silent = capture("silent")
    assert unread(silent), "DND suppressed the unread badge"
    assert changed(before, silent, popup) < 60, "inbox did not close"
    assert changed(before, silent, bottom) < 60, "DND allowed a bottom banner"
    assert changed(before, silent, top) < 60, "DND allowed a top banner"
    step("^", 0.5)
    saved = capture("received")
    assert not unread(saved)
    assert changed(empty, saved, message) > 1500, "silent item missing"
    dismiss(saved)
    until(lambda: (second, 2) in closed, "a user dismissal for the silent message")
    assert closed == [(first, 2), (second, 2)]
    # Use the actual shortcut and a fresh notification for each transition.
    # Gaming Mode must leave an existing quiet preference intact on exit.
    step("^", 0.45)
    step("@", 0.5)
    step("@", 0.5)
    step("^", 0.5)
    kept = capture("kept-dnd")
    assert dnd_difference(quiet, kept) < 10, "Gaming Mode cleared DND"
    toggle_dnd(kept)
    assert dnd_difference(inbox, capture("alerts-on")) < 10, "DND stayed on"
    step("^", 0.45)
    step("@", 0.5)
    third = notify("Match started", "Check the inbox after playing.")
    time.sleep(0.55)
    game = capture("gaming")
    assert unread(game), "Gaming Mode lost the unread badge"
    assert changed(before, game, bottom) < 60, "Gaming Mode allowed a banner"
    assert changed(before, game, top) < 60, "Gaming Mode moved a banner to the top"
    step("^", 0.5)
    stored = capture("gaming-inbox")
    assert not unread(stored)
    dismiss(stored)
    until(lambda: (third, 2) in closed, "a user dismissal in Gaming Mode")
    assert changed(capture("gaming-empty"), stored, message) > 1500, "Gaming Mode lost a notification"
    step("^", 0.45)
    step("@", 0.5)
    fourth = notify("Match finished", "Banners should now be visible again.")
    time.sleep(0.55)
    resumed = capture("gaming-resumed")
    assert unread(resumed)
    assert changed(before, resumed, bottom) > 12000, "Gaming Mode left alerts muted"
    step("^", 0.5)
    dismiss(capture("resumed-inbox"))
    until(lambda: (fourth, 2) in closed, "a user dismissal after Gaming Mode")
    assert closed == [(ident, 2) for ident in (first, second, third, fourth)]
    assert owner(bus, SERVICE) == server


def main():
    check_sandbox()
    # Remove the live system monitor only from the test profile so the
    # wallpaper at both edges is a stable reference for banner comparisons.
    profile = Path(os.environ["XDG_CONFIG_HOME"]) / "aster-desktop/nested/aster-desktop"
    profile.mkdir(parents=True, exist_ok=True)
    (profile / "desktop.json").write_text('{"widgets":[]}')
    # Pin daylight and weather so a dark scene at the lower edge cannot
    # conceal a compact dark popup in the full-frame difference checks.
    (profile / "wallpaper.json").write_text(
        '{"source":"breakwater","daylight":{"light":"day","weather":"fog"}}')
    outer = connect(os.environ["DBUS_SESSION_BUS_ADDRESS"])
    kwin = until(lambda: owner(outer, "org.kde.KWin"), "the private KWin bus name")
    original = owner(outer, SERVICE)
    changes = []
    outer.signal_subscribe(DAEMON, DAEMON, "NameOwnerChanged", "/org/freedesktop/DBus",
                           SERVICE, Gio.DBusSignalFlags.NONE,
                           lambda *args: changes.append(args[5].unpack()))
    with (OUT / "cosmic-inbox.log").open("w") as log:
        app = subprocess.Popen([ROOT / "run", "--cosmic"], stdout=log, stderr=subprocess.STDOUT)
        try:
            pid, address = until(nested_child, "the packaged COSMIC shell")
            inner = connect(address)
            assert daemon(outer, "GetId") != daemon(inner, "GetId")
            exercise(inner, pid)
            # End only the verified nested shell. The production launcher is
            # responsible for shutting down its own compositor and bus.
            os.kill(pid, signal.SIGTERM)
            app.wait(timeout=6)
            until(inner.is_closed, "private D-Bus shutdown")
            assert owner(outer, "org.kde.KWin") == kwin
            assert owner(outer, SERVICE) == original and not changes, "outer name changed"
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(5)
    print("Packaged Aster owner, banner, badge, DND, Gaming Mode, dismissals and KWin isolation passed")


if __name__ == "__main__":
    main()
