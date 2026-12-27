"""Exercise real Qt window controls, with scripts/test-wayland --nested windows.

Spectacle reads the private KWin scanout so we see both COSMIC's titlebar
and Konsole's toolbar. Rendering Aster's GTK tree alone would omit both.
"""
from itertools import groupby
import os
from pathlib import Path
import subprocess
import time
from threading import Thread
from typing import NamedTuple

from PIL import Image, ImageChops

assert os.environ["HOME"] == "/case/fixture/home"
assert os.environ["XDG_RUNTIME_DIR"] == "/case/fixture/runtime"
assert os.environ["WAYLAND_DISPLAY"] == "wayland-aster"
assert os.environ["ASTER_TEST_COMPOSITOR"] == "cosmic"
assert os.environ["ASTER_TEST_OUTPUT"] == "/case/results"
assert os.environ["ASTER_TEST_PULSE"] == "/case/fixture/runtime/shift"
OUT = Path("/case/results")
PULSE = Path(os.environ["ASTER_TEST_PULSE"])
RUN = "/case/test app/run"
KEY_NAMES = ("CODEX_API_KEY", "ANTHROPIC_API_KEY", "GEMINI_API_KEY")


def plasma_environment():
    # Model the defaults inherited from a Plasma session without sharing
    # its profile. The complete palette must come from Aster's launcher.
    defaults = Path("/case/fixture/kdedefaults")
    defaults.mkdir()
    (defaults / "kdeglobals").write_text("""[General]
ColorScheme=BreezeDark
[Icons]
Theme=breeze-dark
[KDE]
widgetStyle=Breeze
""")
    return {
        **os.environ,
        **dict.fromkeys(KEY_NAMES, "offline"),
        "KDE_FULL_SESSION": "true",
        "KDE_SESSION_VERSION": "6",
        "XDG_CONFIG_DIRS": f"{defaults}:/etc/xdg:/usr/share/kde-settings/kde-profile/default/xdg",
    }


def step(key, duration=0.13):
    PULSE.write_bytes(key.encode())
    time.sleep(duration)


def click(key):
    step(key)
    step("b", 0.09)
    step("u", 0.6)


def capture(name):
    path = OUT / f"cosmic-windows-{name}.png"
    path.unlink(missing_ok=True)
    subprocess.run(["spectacle", "-b", "-f", "-n", "-o", path],
                   timeout=6, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    image = Image.open(path).convert("RGB")
    assert image.size == (1600, 1000), image.size
    return image


class Window(NamedTuple):
    left: int
    top: int  # first row below the titlebar
    width: int
    glyph_peak: int


def controls(image, *, toolbar=False):
    # COSMIC centers Qt's initial window, but its outer size depends on the
    # Konsole font. Find the solid strip behind the title on either side of
    # the centered text. The same search works for a maximized window.
    px = image.load()
    for color, group in groupby(range(340), lambda y: px[650, y]):
        rows = list(group)
        # Match Lumen's #1d212b frame, allowing a rounding step when the
        # nested compositor blends and quantizes its intermediate buffer.
        if not 25 <= len(rows) <= 50 or max(abs(a - b) for a, b in zip(color, (29, 33, 43))) > 1:
            continue
        y = rows[len(rows) // 2]
        xs = [x for x in range(1600) if px[x, y] == color]
        if len(xs) < 600 or px[950, y] != color:
            continue
        left, right = min(xs), max(xs) + 1
        break
    else:
        raise AssertionError("No Lumen-colored COSMIC titlebar on Konsole")
    if left > 0:
        assert px[left, rows[0]] != color and px[right - 1, rows[0]] != color, "square floating frame"
    centers = [right - distance for distance in (104, 64, 24)]
    # The seat accepts just the three titlebar targets. A passing test
    # requires actual glyphs, even if the invisible controls still respond.
    (PULSE.parent / "konsole-controls").write_text(" ".join(map(str, [*centers, y])))
    counts = []
    for cx in centers:
        ink = sum(abs(sum(px[i, j]) - sum(color)) > 110
                  for i in range(cx - 11, cx + 12) for j in range(y - 11, y + 12))
        counts.append(ink)
    cyan = sum(g > 160 and b > 160 and min(g, b) - r > 60
               for j in range(max(0, rows[0] - 7), rows[0])
               for r, g, b in (px[i, j] for i in range(left + 12, right - 12)))
    print(f"Titlebar {color} x={left}..{right} y={y}, glyph pixels {counts}, cyan {cyan}", flush=True)
    peak = max(max(px[i, j]) for cx in centers
               for i in range(cx - 11, cx + 12) for j in range(y - 11, y + 12))
    top = rows[-1] + 1
    if toolbar:
        # Check for light, nearly white title text and glyphs independent
        # of focus dimming on an inactive window.
        assert min(max(min(px[i, j]) for i in range(cx - 11, cx + 12)
                       for j in range(y - 11, y + 12)) for cx in centers) > 165, "dim frame symbols"
        assert max(min(px[i, j]) for i in range(690, 910) for j in rows) > 210, "dim frame title"
        # Sample the enabled New Tab and Split View controls, excluding
        # the disabled Copy action and the divider below the toolbar.
        patch = image.crop((left + 8, top + 5, left + 215, top + 38))
        histogram = patch.convert("L").histogram()
        background = max(range(256), key=histogram.__getitem__)
        light = sum(histogram[background + 100:])
        print(f"Konsole toolbar gray level {background}, bright pixels {light}", flush=True)
        assert background < 110 and light > 80, "unreadable Breeze Dark toolbar"
    assert cyan < 30, "unexpected cyan focus frame"
    assert min(counts) >= 8, "missing titlebar symbol"
    return Window(left, top, right - left, peak)


def konsole():
    return subprocess.run(["pgrep", "-x", "konsole"], stdout=subprocess.DEVNULL).returncode == 0


def check_client_environment():
    # /proc is mounted inside this new PID namespace and the launcher was
    # given only synthetic values. Compare names without logging any values.
    pid = int(subprocess.check_output(["pgrep", "-o", "-x", "konsole"]))
    fields = Path(f"/proc/{pid}/environ").read_bytes().split(b"\0")
    names = {field.partition(b"=")[0] for field in fields}
    assert not any(key.encode() in names for key in KEY_NAMES), "provider key reached Konsole"


def drag(window, active, desktop):
    """Measure the rendered client while the private seat holds its titlebar."""
    grip = (window.left + 185, window.top - 18)
    point_file = PULSE.parent / "aster-window-point"

    def point(dx, delay):
        point_file.write_text(f"{grip[0] + dx} {grip[1]}")
        step(":", delay)

    # The first solid line of the dark terminal is distinct from the bright
    # sky and shadows here. Compare it at several heights so a rigid move
    # cannot accidentally pass the deformation check.
    def edge(frame):
        px = frame.load()
        return [next(x for x in range(window.left - 110, window.left + 320)
                     if px[x, y][2] < 70)
                for y in range(window.top + 125, window.top + 330, 24)]

    def sweep():
        for dx in range(8, 233, 8):
            point(dx, 0.018)

    point(0, 0.15)
    step("b", 0.12)
    try:
        moving = Thread(target=sweep)
        moving.start()
        time.sleep(0.11)
        try:
            mid = capture("drag")
        finally:
            moving.join()
        point(100, 0.55)
        held = capture("held")
        print(f"Window edges before, during and after motion {edge(active)} "
              f"{edge(mid)} {edge(held)}", flush=True)
        assert max(edge(mid)) - min(edge(mid)) >= 2, "window did not bend during drag"
        assert all(abs(x - window.left - 100) <= 2 for x in edge(held)), "window did not settle"
        sample = (740, window.top + 225)
        base = active.getpixel(sample)
        blend = held.getpixel(sample)
        sky = desktop.getpixel(sample)
        print(f"Konsole {base}, held {blend}, backdrop {sky}", flush=True)
        assert all(abs(v - (0.92 * b + 0.08 * s)) <= 3
                   for v, b, s in zip(blend, base, sky)), "unexpected drag opacity"
        assert max(abs(v - b) for v, b in zip(blend, base)) >= 4, "opaque during drag"
    finally:
        point(0, 0.15)
        step("u", 0.55)
    restored = capture("dropped")
    assert edge(restored) == edge(active) and restored.getpixel(sample) == base, "stale drag"


def resized_snap(window, desktop):
    """Snap a real client, resize its inner edge and check the actual frames."""
    def point(x, y, delay=0.10):
        (PULSE.parent / "aster-window-point").write_text(f"{x} {y}")
        step(":", delay)

    def pull(x, y, end_x, end_y):
        point(x, y, 0.2)
        step("b", 0.18)
        point(x + 8, y, 0.1)
        for i in range(1, 13):
            point(x + (end_x - x) * i // 12, y + (end_y - y) * i // 12, 0.04)
        time.sleep(0.17)
        step("u", 0.65)
        point(360, 500)

    def title(name):
        image = capture(name)
        pixels = image.load()
        xs = [x for x in range(1600)
              if all(abs(v - base) <= 1 for v, base in zip(pixels[x, 26], (29, 33, 43)))]
        assert len(xs) > 300, (name, "no snapped title bar")
        bounds = min(xs), max(xs) + 1
        print(name, bounds, flush=True)
        return bounds

    pull(window.left + 185, window.top - 18, 1586, 460)
    left, right = title("snap-right")
    assert 790 <= left <= 820 and 1580 <= right <= 1600
    pull(left - 2, 440, left + 175, 440)
    resized = title("snap-narrow")
    assert resized[0] > left + 120 and resized[1] == right, "inner edge did not move"
    (PULSE.parent / "konsole-controls").write_text(f"{right - 104} {right - 64} {right - 24} 26")
    click("9")
    # Check the exposed wallpaper well inside the former client. The
    # minimize button itself can change color just from pointer hover.
    inside = (resized[0] + 12, 360, resized[0] + 72, 420)
    assert capture("snap-minimized").crop(inside).tobytes() == desktop.crop(inside).tobytes()
    click("[")
    point(360, 500)
    assert title("snap-reactivated") == resized, "taskbar restore lost resized snap"
    click("Q")
    assert controls(capture("snap-maximized")).width > 1580
    click("Q")
    point(360, 500)
    assert title("snap-unmaximized") == resized, "unmaximize lost resized snap"
    (PULSE.parent / "konsole-controls").write_text(f"{right - 104} {right - 64} {right - 24} 26")


def check():
    time.sleep(2.2)
    step("0")
    desktop = capture("desktop")
    step("p", 0.3)
    step("q", 0.3)
    capture("launch")
    step("r", 1.5)
    assert konsole(), "Aster did not launch Konsole"
    check_client_environment()
    # Focus the desktop note, then the window. Leave the terminal prompt
    # empty in all the screenshots used for documentation.
    click("n")
    inactive = controls(capture("unfocused"))
    assert 600 < inactive.width < 1500
    click("=")
    click("0")
    active = capture("active")
    focused = controls(active, toolbar=True)
    print(f"Glyph peaks {inactive.glyph_peak} to {focused.glyph_peak}", flush=True)
    assert focused.glyph_peak > inactive.glyph_peak + 25, "titlebar focus state did not change"

    drag(focused, active, desktop)
    step("Q", 0.4)
    capture("hover")
    click("Q")
    step("0", 0.6)
    assert controls(capture("maximized")).width > 1580, "maximize missed"
    click("Q")
    step("0", 0.6)
    restored = controls(capture("restored"))
    assert abs(focused.width - restored.width) <= 10, "restore missed"

    # Observe actual pixels as well as process state. Minimize and Close
    # should both expose wallpaper but only Close should end the process.
    middle = (540, 270, 1060, 620)
    clear = desktop.crop(middle).tobytes()
    click("9")
    minimized = capture("minimized")
    assert minimized.crop(middle).tobytes() == clear, "minimize missed"
    assert konsole(), "minimize closed the client"
    # Only Konsole was added to this part of the panel. Locate its new
    # label rather than assuming a fixed width for Files and other tools.
    panel = (500, 955, 1120, 984)
    changed = ImageChops.difference(desktop.crop(panel), minimized.crop(panel)).convert("L")
    label = changed.point(lambda v: 255 if v > 90 else 0).getbbox()
    assert label and 24 < label[2] - label[0] < 200, "missing Konsole task"
    center = panel[0] + (label[0] + label[2]) // 2
    (PULSE.parent / "drag-icons").write_text(f"{center} {center}")
    click("[")
    step("0", 0.4)
    blank = capture("reactivated")
    active = controls(blank)
    assert abs(focused.width - active.width) <= 10 and konsole(), "taskbar did not restore Konsole"
    # Moving the pointer into the client does not click it. Four inert
    # fixture letters should reach the prompt after taskbar activation
    # alone. Never press Return. A blinking cursor changes only one cell.
    step("q", 0.3)
    typed = capture("keyboard-focus")
    x, y = active.left, active.top
    patch = (x + 2, y + 34, x + 240, y + 100)
    diff = ImageChops.difference(blank.crop(patch), typed.crop(patch)).convert("L")
    bounds = diff.point(lambda v: 255 if v > 70 else 0).getbbox()
    assert bounds and bounds[2] - bounds[0] >= 20, "Konsole did not receive keyboard focus"
    resized_snap(active, desktop)
    click("z")
    assert capture("closed").crop(middle).tobytes() == clear, "close missed"
    assert not konsole(), "client still running"
    print("Visible controls, maximize, restore, minimize, reactivation and close passed")


# This .desktop entry has an unambiguous search prefix. Starting Konsole
# from Aster also exercises the session's actual Qt environment and bus.
entries = Path(os.environ["XDG_DATA_HOME"]) / "applications"
entries.mkdir(exist_ok=True)
(entries / "aster-konsole.desktop").write_text("""[Desktop Entry]
Type=Application
Name=Zxqw Konsole
Icon=utilities-terminal
Exec=/usr/bin/konsole --separate
""")
with (OUT / "cosmic-windows.log").open("w") as log:
    env = plasma_environment()
    app = subprocess.Popen([RUN, "--nested"], env=env, stdout=log, stderr=subprocess.STDOUT)
    try:
        check()
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(5)
