"""Check the *presented* Wayland pixels after dragging the assistant.

Drawing a fresh snapshot of GTK widgets omits artifacts in a previously
submitted Wayland buffer. Capture the private virtual screen instead. An
empty widget layout and a paused SVG give the comparison a stable reference.
The motion variant checks the stationary ridges underneath the moving sky.
"""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
from PIL import Image

assert os.environ["HOME"] == "/case/fixture/home"
assert os.environ["XDG_RUNTIME_DIR"] == "/case/fixture/runtime"
assert os.environ["WAYLAND_DISPLAY"] == "wayland-aster"
assert os.environ["ASTER_TEST_OUTPUT"] == "/case/results"
MODE = os.environ["ASTER_TEST_COMPOSITOR"]
CHECK = sys.argv[1]
MOVING = CHECK == "repaint-motion"
NESTED = MODE == "cosmic"
RUN = "/case/test app/run"
PROFILE = Path(os.environ["XDG_CONFIG_HOME"]) / "aster-desktop"
if NESTED:
    PROFILE /= "nested/aster-desktop"
PROFILE.mkdir(parents=True, exist_ok=True)
OUT = Path(os.environ["ASTER_TEST_OUTPUT"])
KEYS = Path(os.environ["ASTER_TEST_PULSE"])


def step(key, duration=0.10):
    KEYS.write_bytes(key.encode())
    time.sleep(duration)


def capture(name):
    path = OUT / f"{MODE}-{CHECK}-{name}.png"
    path.unlink(missing_ok=True)
    subprocess.run(["spectacle", "-b", "-f", "-n", "-o", path],
                   timeout=5, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    image = Image.open(path)
    assert image.size == (1600, 1000), image.size
    image.load()
    return image


def move(x, y, duration=0.10):
    (KEYS.parent / "aster-window-point").write_text(f"{x} {y}")
    step(":", duration)


def assistant_bounds(image):
    # Native tools are centered in the work area. Preview tools are
    # right-aligned. Find the actual solid panel edges in either case.
    pixel = image.load()
    def body(x, y):
        return pixel[x, y][:3] == (22, 25, 34)
    across = [x for x in range(1600) if body(x, 360)]
    assert across, "no Assistant body"
    left, right = min(across), max(across)
    assert 495 <= right - left <= 550, (left, right)
    bottom = max(y for y in range(950) if body(left + 16, y))
    return left, right, bottom


def measure(first, second, area):
    left, top, right, bottom = area
    a, b = first.load(), second.load()
    peak = changed = 0
    for y in range(top, bottom, 3):
        for x in range(left, right):
            reference = b[x, y][:3]
            if a[x, y][:3] == reference:
                continue
            delta = max(abs(c - d) for c, d in zip(a[x, y][:3], reference))
            # Nested composition rounds both the transparent overlay and
            # its final blend. Keep the original threshold between frames
            # with the same backdrop.
            changed += delta > 1
            peak = max(peak, delta)
    print(area, "changed samples", changed, "largest channel difference", peak, flush=True)
    return changed


def client_bounds(image):
    # Sample the solid test surface. COSMIC is free to move the window
    # between frames, so never assume that a given corner stays anchored.
    pixels = image.load()
    points = [(x, y) for y in range(0, 920, 10) for x in range(0, 1600, 10)
              if pixels[x, y][:3] == (0, 255, 0)]
    assert points, "independent client not visible"
    xs, ys = zip(*points)
    return min(xs), min(ys), max(xs), max(ys)


def check_limit(mode, bounds, wait_for, trace):
    # Drag past both possible caps. A zero limit means the *other* axis
    # must grow by the entire drag distance. This corner grip is available
    # anywhere inside the green fixture, even if the compositor moves it.
    left, top, right, bottom = bounds
    x, y = (left + right) // 2, (top + bottom) // 2
    point = KEYS.parent / "aster-window-point"
    point.write_text(f"{x} {y}")
    step(":")
    step("b")
    wait_for("/tmp/resize-started")
    for i in range(1, 5):
        point.write_text(f"{x + 65 * i} {y + 40 * i}")
        step(":", 0.14)
    step("u", 0.35)

    # An initial configure(0, 0) lets the client choose its starting size.
    # After the resize request every configure must have two valid axes.
    before, start, during = trace.read_text().partition(".resize(wl_seat")
    sizes = [(int(w), int(h)) for w, h in
             re.findall(r"xdg_toplevel\S+\.configure\((\d+), (\d+),", during)]
    cap = (550, 0) if mode == "width-limit" else (0, 410)
    assert ".set_min_size(200, 120)" in before and f".set_max_size{cap}" in before, mode
    assert start and sizes, mode
    visible = client_bounds(capture(f"{mode}-after"))
    print("Client resize", mode, sizes, "visible bounds", visible, flush=True)
    assert all(200 <= w <= (cap[0] or 1600) and 120 <= h <= (cap[1] or 1000)
               for w, h in sizes), sizes
    # The virtual seat rounds fractional coordinates to whole pixels.
    width, height = sizes[-1]
    assert abs(width - (cap[0] or 430 + 260)) <= 2, sizes
    assert abs(height - (cap[1] or 320 + 160)) <= 2, sizes
    # Samples are 10 px apart at both edges. Confirm that GTK actually
    # painted the requested size, independently of the resize-trail check.
    x1, y1, x2, y2 = visible
    assert abs(x2 - x1 - width) <= 20 and abs(y2 - y1 - height) <= 20, visible


def check_client(clear, mode="resize"):
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    socket = next(s for s in runtime.glob("aster.*/wayland-*") if s.is_socket())
    env = {**os.environ, "XDG_RUNTIME_DIR": str(socket.parent), "WAYLAND_DISPLAY": socket.name}
    for marker in ("/tmp/other-active", "/tmp/resize-started"):
        Path(marker).unlink(missing_ok=True)
    trace = Path("/tmp/resize-client.log")
    args = ["python3", "-B", "/case/bin/other.py", f"--{mode}"]
    if mode == "resize":
        client = subprocess.Popen(args, env=env)
    else:
        env["WAYLAND_DEBUG"] = "client"
        with trace.open("w") as log:
            client = subprocess.Popen(args, env=env, stderr=log)

    def wait_for(marker):
        deadline = time.monotonic() + 6
        while not Path(marker).exists():
            assert client.poll() is None and time.monotonic() < deadline, marker
            time.sleep(0.05)
        time.sleep(0.45)

    try:
        wait_for("/tmp/other-active")
        if mode != "resize":
            check_limit(mode, client_bounds(capture(f"{mode}-before")), wait_for, trace)
            return
        left, top, right, bottom = client_bounds(capture("client-large"))
        step("I")
        step("b")
        wait_for("/tmp/resize-started")
        for _ in range(20):
            step("T", 0.05)
        step("u", 0.45)
        step("0", 0.30)
        small = capture("client-small")
        x1, y1, x2, y2 = client_bounds(small)
        print("Client bounds", (left, top, right, bottom), "to", (x1, y1, x2, y2), flush=True)
        assert right - left > 1000 and bottom - top > 525
        assert x2 - x1 < 525 and y2 - y1 < 400
        # Check the wider of the two exposed strips. Leave the current
        # window's own shadow alone and keep clear of its rounded corners.
        a, b = max([(left, x1 - 120), (x2 + 120, right)], key=lambda pair: pair[1] - pair[0])
        assert b - a > 200
        assert measure(clear, small, (a, top + 30, b, bottom - 30)) == 0, "client resize trail"
    finally:
        client.terminate()
        client.wait(5)


# Only the isolated app sees these settings. No host window or profile is
# accessible in this namespace. Reproduce the left-edge drag with the Dock.
(PROFILE / "desktop.json").write_text('{"widgets":[]}')
(PROFILE / "wallpaper.json").write_text(json.dumps({
    "source": "northlight",
    "playback": {"paused": not MOVING, "fps": 12, "smooth": True},
}))
(PROFILE / "taskbar.json").write_text('{"dock":true}')
args = ["--cosmic", "--assistant"] if NESTED else ["--fullscreen"]
app = subprocess.Popen([RUN, *args], env={**os.environ, "GTK_THEME": "Breeze-Dark"})
try:
    time.sleep(2.1)
    if not NESTED:
        subprocess.run([RUN, "--assistant"], check=True)
    step("0", 0.9)
    first = capture("initial")
    left, right, bottom_edge = assistant_bounds(first)
    # The native compositor offers an exterior resize margin. The
    # preview draws its resize handles just inside the panel.
    grip = left - 2 if NESTED else left
    width = 440 if NESTED else 880
    y = 460
    move(grip, y)
    step("b")
    move(grip - width, y, 0.14)
    # GTK's drag recognizer starts the resize on its first motion beyond
    # the threshold. Deliver the next real sample before checking geometry.
    move(grip - width + width // 40, y, 0.45)
    wide = capture("wide")
    for i in range(2, 21):
        move(grip - width + width * i // 40, y, 0.045)
    time.sleep(0.2)
    during = capture("during")
    for i in range(21, 41):
        move(grip - width + width * i // 40, y, 0.045)
    step("u", 0.45)
    step("0", 0.35)
    final = capture("restored")
    x = (left + right) // 2
    y = bottom_edge + (4 if NESTED else 0)
    move(x, y)
    step("b")
    for i in range(1, 33):
        move(x, y - i * (7 if NESTED else 12), 0.045)
    step("u", 0.45)
    step("0", 0.35)
    shorter = capture("shorter")
    step("e", 0.35)
    clear = capture("closed")
    size = json.loads((PROFILE / "assistant-window.json").read_text())
    print("Final size", size, flush=True)
    assert 495 <= size["width"] <= 550 and 440 <= size["height"] <= 560, "bottom drag missed"
    # The band over the mountains never animates, even when the aurora
    # and reflections do. Check the full exposed area in the paused run.
    top, bottom = (595, 666) if MOVING else (110, 850)
    # No modal tint is applied behind independent tools. Compare the
    # newly exposed pixels directly, leaving the live shadow untouched.
    # GTK's preview shadow is wider than the native surface shadow.
    # Keep at least the original preview comparison strip (through x=530).
    shadow = 70 if NESTED else 99
    exposed = (65, top, left - shadow, bottom)
    below = (left + 50, 650 if MOVING else 660, right - 50, 668 if MOVING else 885)
    assert measure(first, wide, (left - width + 40, 595, left - 70, 666)) > (6000 if NESTED else 12000), "left drag missed"
    assert measure(first, during, (65, top, left - width // 2 - shadow, bottom)) == 0, "trail during resize"
    assert measure(first, final, exposed) == 0, "left-edge resize left a trail"
    assert measure(shorter, clear, below) == 0, "bottom-edge resize left a trail"
    assert measure(first, clear, exposed) == 0, "overlay still visible after closing"
    if MOVING:
        assert measure(first, final, (100, 110, left - 70, 400)) > 5000, "animation did not play"
    elif NESTED:
        check_client(clear)
        check_client(clear, "width-limit")
        check_client(clear, "height-limit")
finally:
    if app.poll() is None:
        app.terminate()
        app.wait(5)
