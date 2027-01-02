"""Measure the packaged shell without a debugger or an in-app benchmark.

Use scripts/test-wayland [--nested] performance for a clean default profile.
performance-motion selects Northlight at 12 strict fps in a separate run.
Set ASTER_TEST_SIZE=3440x1440 or 3840x2160 for a full-size KWin output
and ASTER_TEST_WALLPAPER=emberfall, tidelight, starveil, northlight, jellylight, cindergrove or prismflow.
Use --probe-gl to measure the full software GL detection and fallback path.
Record observations, not hardware-dependent performance pass/fail thresholds.
"""
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import time


assert os.environ["HOME"] == "/case/fixture/home"
assert os.environ["XDG_RUNTIME_DIR"] == "/case/fixture/runtime"
assert os.environ["WAYLAND_DISPLAY"] == "wayland-aster"
assert os.environ["ASTER_TEST_OUTPUT"] == "/case/results"
assert os.environ["XDG_CONFIG_HOME"] == "/case/fixture/config"
NESTED = os.environ["ASTER_TEST_COMPOSITOR"] == "cosmic"
GPU = os.environ.get("ASTER_TEST_GPU") == "1"
MOTION = sys.argv[1] == "performance-motion"
SIZE = os.environ.get("ASTER_TEST_SIZE")
ART = os.environ.get("ASTER_TEST_WALLPAPER", "northlight")
LABEL = os.environ["ASTER_TEST_REPORT"]
OUT = Path("/case/results") / LABEL
RUN = "/case/test app/run"
PULSE = Path("/case/fixture/runtime/shift")
HZ = os.sysconf("SC_CLK_TCK")


def key(keys, delay=0.10):
    PULSE.write_bytes(keys.encode("ascii"))
    time.sleep(delay)


def process(name):
    for entry in Path("/proc").glob("[0-9]*"):
        try:
            if (entry / "comm").read_text().strip() == name:
                return entry
        except (FileNotFoundError, ProcessLookupError):
            pass
    raise RuntimeError(f"No {name} process. Check {OUT}.log")


def cpu(proc):
    # stat counts aggregate CPU ticks for the process and all its threads.
    # schedstat adds sub-tick precision for the UI thread when available.
    fields = (proc / "stat").read_text().rsplit(") ", 1)[1].split()
    schedule = proc / "schedstat"
    ui_ns = int(schedule.read_text().split()[0]) if schedule.exists() else 0
    return int(fields[11]) + int(fields[12]), ui_ns


def footprint(proc):
    memory = {}
    for line in (proc / "smaps_rollup").read_text().splitlines():
        if line.startswith(("Rss:", "Pss:", "Private_Dirty:")):
            field, amount, _ = line.split()
            memory[field[:-1]] = int(amount)
    return memory


def sample(label, processes):
    start = time.monotonic()
    initial = [cpu(proc) for proc in processes.values()]
    time.sleep(6.3)  # At least two three-second widget refreshes.
    final = [cpu(proc) for proc in processes.values()]
    elapsed = time.monotonic() - start
    for (name, proc), (t0, ns0), (t1, ns1) in zip(processes.items(), initial, final):
        memory = footprint(proc)
        ui = f", main thread {(ns1-ns0)/1e6:.2f} ms" if ns1 else ""
        note(f"{label} · {name} · RSS {memory['Rss']} KiB, PSS {memory['Pss']} KiB, "
             f"private dirty {memory['Private_Dirty']} KiB · {t1-t0} ticks at {HZ} Hz "
             f"over {elapsed:.2f} s ({100*(t1-t0)/HZ/elapsed:.2f}% of one core){ui}")


def note(line):
    print(line, flush=True)
    print(line, file=report, flush=True)


def exercise(app):
    time.sleep(2.8)
    assert app.poll() is None
    shell = process("aster-desktop")
    processes = {"Aster": shell}
    env = os.environ.copy()
    if NESTED:
        processes["aster-comp"] = process("aster-comp")
        # Route second launches to the private instance. This /proc is
        # mounted by Bubblewrap and the complete session starts with env -i.
        for field in (shell / "environ").read_bytes().split(b"\0"):
            name, _, value = field.partition(b"=")
            if name in (b"XDG_RUNTIME_DIR", b"WAYLAND_DISPLAY", b"DBUS_SESSION_BUS_ADDRESS", b"XDG_CONFIG_HOME"):
                env[name.decode()] = os.fsdecode(value)
        assert env["XDG_RUNTIME_DIR"].startswith("/case/fixture/runtime/aster.")
        assert env["DBUS_SESSION_BUS_ADDRESS"] != os.environ["DBUS_SESSION_BUS_ADDRESS"]
        key("0bu")  # Give the nested surface a valid seat serial.
    note(f"{LABEL} · " + (f"{ART.title()}, 12 strict fps requested" if MOTION else "default profile"))
    if MOTION:
        observed = [line for line in OUT.with_suffix(".log").read_text().splitlines()
                    if line.startswith("Wallpaper layers: ")]
        assert observed, "The animated scene did not use cached layers"
        note(observed[-1])
        engines = [line for line in OUT.with_suffix(".log").read_text().splitlines()
                   if line.startswith("Using ") and " wallpaper rendering:" in line]
        assert engines and engines[-1].startswith("Using GPU" if GPU else "Using Cairo"), engines
        note(engines[-1])
        if SIZE and not NESTED:
            assert f"{SIZE.replace('x', '×')} output" in observed[-1], "unexpected render size"
    sample("Startup settled", processes)

    # Time the actual launcher and GApplication round trip. Input checks and
    # waits are outside the timer. This does not measure scanout latency.
    times = {"palette": [], "settings": []}
    retained = []
    for _ in range(4):
        for page, values in times.items():
            start = time.monotonic()
            subprocess.run([RUN, "--" + page], env=env, check=True, timeout=5,
                           stdout=log, stderr=subprocess.STDOUT)
            values.append((time.monotonic() - start) * 1000)
            time.sleep(0.26)
            # Distinct clipboard text proves the newly opened search field
            # took focus. Enter only on Settings' fixed "gpu" result.
            settings = page == "settings"
            key("%*" if settings else "q")
            key("Y")
            copied = subprocess.run(["wl-paste", "--no-newline"], env=env, capture_output=True, timeout=2)
            assert copied.stdout == (b"gpu" if settings else b"zxqw"), f"No input in {page}"
            if settings:
                key("r", 0.15)
                key("e")  # Clear settings filter before dismissing the page.
            key("e", 0.15)
        retained.append(footprint(shell)["Private_Dirty"])
    note(f"Aster private dirty after each pair (KiB) · {retained}")
    for page, values in times.items():
        note(f"--{page} request ms · first {values[0]:.1f}, warm median {median(values[1:]):.1f}")
    time.sleep(1.2)
    sample("After closing 4 pairs", processes)
    if NESTED and not MOTION:
        # Opening the same page repeatedly can miss retired layer surfaces.
        # Alternate a regular window and a full-output overlay. Sample after
        # dismissal, outside both timing series above.
        retired = []
        for _ in range(8):
            for page in ("settings", "canvas"):
                subprocess.run([RUN, "--" + page], env=env, check=True, timeout=5,
                               stdout=log, stderr=subprocess.STDOUT)
                time.sleep(0.40)
                key("e", 0.18)
            retired.append(footprint(processes["aster-comp"])["Private_Dirty"])
        note(f"Compositor private dirty after Settings and Canvas (KiB) · {retired}")
    if NESTED:
        for step in ("|" if GPU or SIZE else "7", "b", "u"):
            key(step)
    else:
        key("8")
    assert app.wait(5) == 0


profile = Path(os.environ["XDG_CONFIG_HOME"]) / "aster-desktop"
if NESTED:
    profile /= "nested/aster-desktop"
# session.sh creates just the Quick Setup marker for a returning user.
# Reject other preferences so a saved wallpaper or layout cannot skew the run.
assert PULSE.is_fifo() and not profile.is_symlink()
assert list(profile.iterdir()) == [profile / "welcome.json"], profile
assert json.loads((profile / "welcome.json").read_text()) is True
if MOTION:
    (profile / "wallpaper.json").write_text(json.dumps({
        "source": ART, "playback": {"fps": 12, "smooth": False, "paused": False}
    }))
with OUT.with_suffix(".txt").open("w") as report, OUT.with_suffix(".log").open("w") as log:
    flags = ["--nested"] if NESTED else ["--fullscreen"] if SIZE else []
    app = subprocess.Popen([RUN, *flags],
                           stdout=log, stderr=subprocess.STDOUT)
    try:
        exercise(app)
        if MOTION and os.environ.get("ASTER_TEST_GL_PROBE") == "1":
            assert "Using Cairo wallpaper rendering:" in OUT.with_suffix(".log").read_text()
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(4)
