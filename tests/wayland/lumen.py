"""Black-box tests of the optimized Lumen launcher in scripts/test-wayland.

All input goes to the private virtual seat. Read only the disposable process
namespace, synthetic files and private clipboard. No app-only test switches.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
from urllib.parse import unquote_to_bytes


HOME = Path("/case/fixture/home")
RUNTIME = Path("/case/fixture/runtime")
CONFIG = Path("/case/fixture/config/aster-desktop")
ROOT = Path("/case/test app")
PULSE = RUNTIME / "shift"
MODE = os.environ["ASTER_TEST_COMPOSITOR"]
DESKTOP = sys.argv[1:] == ["--desktop"]
assert Path.home() == HOME and os.environ["XDG_RUNTIME_DIR"] == str(RUNTIME)
assert os.environ["ASTER_TEST_OUTPUT"] == "/case/results" and PULSE.is_fifo()
assert MODE in ("cosmic", "kwin") and os.environ["ASTER_PRIVATE_TRAY_TEST"] == "1"
assert (RUNTIME / os.environ["WAYLAND_DISPLAY"]).is_socket()
assert not DESKTOP or MODE == "cosmic"
OUT = Path(f"/case/results/lumen-release-{MODE}")
FOLDER = HOME / "Étude Ω #1"
LEGACY = Path("/tmp") / os.fsdecode(b"legacy %\xff")
KEYS = ("CODEX_API_KEY", "ANTHROPIC_API_KEY", "GEMINI_API_KEY")
ENV = {**os.environ, **dict.fromkeys(KEYS, "synthetic"), "G_DEBUG": "fatal-criticals"}


def step(key, seconds=0.1):
    PULSE.write_bytes(key.encode("ascii"))
    time.sleep(seconds)


def require_running(app, when):
    status = app.poll()
    assert status is None, f"Lumen exited with status {status} {when}. See {OUT}.log"


def until(check, description, timeout=5):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = check()
        if result:
            return result
        time.sleep(0.01)
    raise AssertionError(f"Timed out waiting for {description}. See {OUT}.log")


def processes():
    """The desktop and Lumen share an executable. Distinguish by argv."""
    result = {}
    for process in Path("/proc").glob("[0-9]*"):
        try:
            if (process / "exe").readlink() == ROOT / "dist/aster-desktop":
                args = (process / "cmdline").read_bytes().split(b"\0")
                result[int(process.name)] = "files" if args[1:2] == [b"--files"] else "desktop"
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            pass
    return result


def owner(name):
    # Query the bus daemon itself, without activating the named application.
    reply = subprocess.run(["gdbus", "call", "--session", "--dest", "org.freedesktop.DBus",
                            "--object-path", "/org/freedesktop/DBus",
                            "--method", "org.freedesktop.DBus.GetConnectionUnixProcessID",
                            f"io.asterdesktop.{name}"], capture_output=True, timeout=2)
    if reply.returncode:
        assert b"NameHasNoOwner" in reply.stderr, reply.stderr
        return None
    return int(re.search(rb"uint32 (\d+)", reply.stdout)[1])


def credentials_absent(pid):
    names = {item.partition(b"=")[0] for item in Path(f"/proc/{pid}/environ").read_bytes().split(b"\0")}
    assert not names.intersection(k.encode() for k in KEYS), "A provider key reached Lumen"


def location(folder, env=None):
    """Read the location a user sees, including percent-encoded raw bytes."""
    expected = os.fsencode(folder)

    def received():
        step("!", 0.04)  # Ctrl+L
        step("Y", 0.05)  # Ctrl+A and Ctrl+C
        value = subprocess.run(["wl-paste", "--no-newline"], env=env, timeout=2,
                               capture_output=True).stdout
        if value.startswith(b"file://"):
            value = unquote_to_bytes(value[len(b"file://"):])
        return value == expected

    until(received, repr(expected))
    step("e")


def preference(key, value):
    profile = CONFIG / "nested/aster-desktop" if DESKTOP else CONFIG
    path = profile / "lumen.json"
    until(lambda: path.exists() and json.loads(path.read_bytes())[key] is value,
          f"{key} = {value}")
    if key == "grid":
        mode = "icons" if value else "details"
        assert json.loads((profile / "lumen-views.json").read_bytes())["mode"] == mode
        saved = json.loads((profile / "lumen-folder-views.json").read_bytes())
        assert len(saved) == 1 and saved[0]["view"]["mode"] == "details"


def folder_views():
    """Exercise the default per-folder layouts before the global compatibility checks."""
    profile = CONFIG / "nested/aster-desktop" if DESKTOP else CONFIG
    saved = profile / "lumen-folder-views.json"
    folder = hashlib.sha256(os.fsencode(FOLDER)).hexdigest()

    def selected(mode):
        if not saved.exists():
            return False
        entries = json.loads(saved.read_bytes())
        return [(entry["folder"], entry["view"]["mode"]) for entry in entries] == [(folder, mode)]

    assert not saved.exists()
    for key, mode in (("&", "icons"), ("(", "details")):
        step(key)
        until(lambda: selected(mode), f"folder view = {mode}")
        assert not (profile / "lumen-views.json").exists()
        legacy = profile / "lumen.json"
        assert not legacy.exists() or not json.loads(legacy.read_bytes()).get("grid", False)

    # Exercise live updates from Settings in this private profile. The same
    # shortcuts must now persist global choices and leave folder views intact.
    settings = profile / "lumen-tools.json"
    options = json.loads(settings.read_bytes()) if settings.exists() else {}
    assert options.get("remember_views", True)
    options["remember_views"] = False
    settings.with_suffix(".tmp").write_text(json.dumps(options))
    settings.with_suffix(".tmp").replace(settings)
    time.sleep(0.5)
    note("Per-folder icon and details views passed")


def note(message):
    print(message, flush=True)
    print(message, file=metrics, flush=True)


def snapshot(pid, label):
    fields = {}
    for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines():
        if line.startswith(("Rss:", "Pss:", "Private_Dirty:")):
            key, value, unit = line.split()
            fields[key[:-1]] = int(value)
            assert unit == "kB"
    assert 0 < fields["Pss"] <= fields["Rss"]
    note(f"{label} (KiB) · " + ", ".join(f"{k} {v}" for k, v in fields.items()))


def ticks(pid):
    # utime and stime are fields 14 and 15, following the PID and (comm).
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(") ", 1)[1].split()
    return int(fields[11]) + int(fields[12])


def standalone():
    assert not processes() and owner("Shell") is None
    FOLDER.mkdir()
    LEGACY.mkdir()
    # Keep this directory empty. GTK has no selection model there, even
    # though the preceding filtered list had one matching entry.
    child = FOLDER / "zxqw samples"
    child.mkdir()
    for index in range(511):
        (FOLDER / f"record {index:03}.txt").write_text("Lumen fixture\n")
    (LEGACY / "Résumé.txt").touch()
    start = time.monotonic()
    app = subprocess.Popen([ROOT / "lumen", FOLDER.name], cwd=HOME, env=ENV,
                           stdout=log, stderr=subprocess.STDOUT)
    try:
        pid = app.pid
        until(lambda: owner("Lumen") == pid, "Lumen bus name")
        note(f"Launcher to bus registration observed in {(time.monotonic()-start)*1000:.0f} ms")
        location(FOLDER)
        note(f"First location verified in {(time.monotonic()-start)*1000:.0f} ms including input waits")
        assert processes() == {pid: "files"} and owner("Shell") is None
        credentials_absent(pid)
        # Allow mapping, initial enumeration and focus transitions to settle.
        # Keep timings descriptive instead of imposing machine-specific limits.
        time.sleep(1)
        snapshot(pid, "One window · 512 entries")
        start = time.monotonic()
        before = ticks(pid)
        time.sleep(3)
        after = ticks(pid)
        note(f"Idle CPU · {before} to {after} ticks (+{after-before}) in "
             f"{time.monotonic()-start:.2f} s at {os.sysconf('SC_CLK_TCK')} Hz")

        step("#")  # New tab
        require_running(app, "opening a new tab")
        step("%")  # Find by name
        require_running(app, "opening the filter")
        step("q", 0.45)
        require_running(app, "filtering")
        step("r", 0.25)
        require_running(app, "entering the selected folder")
        location(child)
        step("$")  # Closing the tab restores the previous directory.
        location(FOLDER)
        folder_views()
        step("&")
        preference("grid", True)
        step("(")
        preference("grid", False)

        # Launch from a different working directory. A second long-lived
        # process, lossy filename conversion or a new tab all fail this test.
        start = time.monotonic()
        subprocess.run([ROOT / "lumen", LEGACY.name], cwd=LEGACY.parent, env=ENV,
                       stdout=log, stderr=subprocess.STDOUT, check=True, timeout=5)
        note(f"Second launcher returned in {(time.monotonic()-start)*1000:.0f} ms")
        location(LEGACY)
        assert owner("Lumen") == pid and processes() == {pid: "files"}
        snapshot(pid, "Two windows in one process")
        # The windows own independent current views. A new tab instead
        # would share the first window's state and toggle hidden back off.
        step(")")
        preference("hidden", True)
        step("$")
        location(FOLDER)
        step(")")
        preference("hidden", True)
        assert app.poll() is None and owner("Shell") is None
        # The no-argument launcher opens Home, regardless of its caller's cwd.
        subprocess.run([ROOT / "lumen"], cwd="/tmp", env=ENV, stdout=log,
                       stderr=subprocess.STDOUT, check=True, timeout=5)
        location(HOME)
        step("$")
        location(FOLDER)
        step("$")
        assert app.wait(4) == 0
        assert not processes() and owner("Lumen") is None and owner("Shell") is None
        assert not (CONFIG / "workspaces.json").exists()
        print("Standalone folder bytes, search, tabs, views, app reuse and shutdown passed", flush=True)
        Path("/tmp/lumen-standalone-passed").touch()
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(3)


def alternate_file_manager():
    """Choose another manager in the profile used by scripts/nested-session."""
    profile = CONFIG / "nested"
    profile.mkdir(mode=0o700, exist_ok=True, parents=True)
    env = {**os.environ, "XDG_CONFIG_HOME": str(profile)}
    apps = Path(os.environ["XDG_DATA_HOME"]) / "applications"
    apps.mkdir(exist_ok=True, parents=True)
    launcher = apps / "different-files.desktop"
    launcher.write_text(
        "[Desktop Entry]\nType=Application\nName=Different Files\n"
        "Exec=/usr/bin/touch /tmp/wrong-manager\n"
        "MimeType=inode/directory;x-scheme-handler/trash;\n"
    )
    for kind in ("inode/directory", "x-scheme-handler/trash"):
        subprocess.run(["gio", "mime", kind, launcher.name], env=env, check=True, timeout=3)
        current = subprocess.check_output(["gio", "mime", kind], env=env, text=True, timeout=3)
        assert launcher.name in current.splitlines()[0], current


def open_bin(env, folder):
    # Real clicks on the default 1600 × 1000 taskbar and popup footer.
    for key in "ibu":
        step(key)
    # Target the center of Open Bin, to the left of Empty Recycle Bin.
    # Clicking the old single-button position now hits the disabled action.
    (RUNTIME / "aster-window-point").write_text("1284 890")
    for key in ":bu":
        step(key)
    location(folder, env)
    assert not Path("/tmp/wrong-manager").exists()
    assert sorted(processes().values()) == ["desktop", "files"]


def nested():
    # A normal ./run --cosmic session has its own compositor, bus and profile.
    # The real global bindings must work even while Lumen has keyboard focus.
    assert not processes()
    alternate_file_manager()
    desktop = subprocess.Popen([ROOT / "run", "--cosmic", "--project", FOLDER], env=ENV,
                               stdout=log, stderr=subprocess.STDOUT)
    try:
        socket = until(lambda: next((s for s in RUNTIME.glob("aster.*/wayland-*") if s.is_socket()), None),
                       "nested desktop socket")
        env = {**os.environ, "WAYLAND_DISPLAY": socket.name, "XDG_RUNTIME_DIR": str(socket.parent)}
        registry = CONFIG / "nested/aster-desktop/workspaces.json"
        until(lambda: registry.exists() and json.loads(registry.read_bytes())["active"], "active project")
        time.sleep(0.6)
        assert list(processes().values()) == ["desktop"]
        # First use must succeed even with no Trash directory on disk.
        bin_folder = Path(os.environ["XDG_DATA_HOME"]) / "Trash/files"
        assert not bin_folder.exists()
        open_bin(env, bin_folder)
        assert "files" in processes().values(), "Leaving an empty bin’s path entry closed Lumen"
        assert not bin_folder.exists()
        step("$")
        until(lambda: list(processes().values()) == ["desktop"], "empty bin to close")
        step(">")
        pid = until(lambda: next((p for p, kind in processes().items() if kind == "files"), None),
                    "Super+E to open Lumen")
        location(FOLDER, env)
        credentials_absent(pid)
        snapshot(pid, "Super+E in the private desktop")
        # The normal project window stays in the same Lumen process and
        # keeps its location when a nonempty bin is opened alongside it.
        bin_folder.mkdir(parents=True)
        item = bin_folder / "map.txt"
        item.write_text("Deleted sample")
        open_bin(env, bin_folder)
        assert processes().get(pid) == "files" and item.read_text() == "Deleted sample"
        step("$")
        location(FOLDER, env)
        note("Tray opened empty and populated Recycle bins in Lumen with another default manager")
        step(")")
        preference("hidden", True)
        step("<", 0.6)  # Ctrl+Alt+E, with focus on the first Lumen window
        folder_views()
        step("&")
        preference("grid", True)
        assert sorted(processes().values()) == ["desktop", "files"]
        step("8")
        # Closing is asynchronous. Confirm the remaining project window
        # has keyboard focus before toggling a preference in that window.
        location(FOLDER, env)
        step(")")
        preference("hidden", False)
        assert processes().get(pid) == "files"
        step("$")
        until(lambda: list(processes().values()) == ["desktop"], "last Lumen window to exit")
        for key in "7bu":
            step(key)
        assert desktop.wait(5) == 0
        assert not socket.parent.exists() and not processes()
        print("Super+E, Ctrl+Alt+E, active project, independent windows and nested exit passed")
    finally:
        if desktop.poll() is None:
            desktop.terminate()
            desktop.wait(4)


mode = "a" if DESKTOP else "w"
with OUT.with_suffix(".log").open(mode) as log, Path(f"{OUT}-memory.txt").open(mode) as metrics:
    nested() if DESKTOP else standalone()
