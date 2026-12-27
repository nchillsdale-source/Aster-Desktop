"""A separate GTK client for the nested shortcut and window-resize checks."""
import os
from pathlib import Path
import sys

assert os.getenv("HOME") == "/case/fixture/home"
assert os.getenv("XDG_RUNTIME_DIR", "").startswith("/case/fixture/runtime/aster.")
import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk

limit = {"--width-limit": (550, 0), "--height-limit": (0, 410)}.get(sys.argv[-1])
if limit or sys.argv[1:] == ["--resize"]:
    # Each synthetic client starts at its own declared size. Reusing
    # "other.py" would restore the preceding test's final window bounds.
    GLib.set_prgname("AsterResizeProbe." + sys.argv[-1].removeprefix("--"))
window = Gtk.Window(title="Editor")
window.set_default_size(480, 320)


def mark_active(widget, _property):
    if widget.is_active():
        if limit:
            # Commit the size hints before the compositor starts the drag.
            widget.queue_draw()
        Path("/tmp/other-active").touch()


if sys.argv[1:] == ["--resize"] or limit:
    # Give the test a known solid surface to find even if the compositor
    # chooses a new position for its windows. No input is sent to the host.
    window.set_decorated(False)
    size = (430, 320) if limit else (1080, 550)
    window.set_default_size(*size)
    area = Gtk.DrawingArea()
    area.add_events(Gdk.EventMask.BUTTON_PRESS_MASK)

    def paint(_widget, cr):
        cr.set_source_rgb(0, 1, 0)
        cr.paint()

    def resize(_widget, event):
        # Use the compositor's interactive resize path, just like dragging
        # the corner of a decorated Wayland window. Any point is a grip.
        window.begin_resize_drag(Gdk.WindowEdge.SOUTH_EAST, event.button,
                                 int(event.x_root), int(event.y_root), event.time)
        Path("/tmp/resize-started").touch()
        return True

    area.connect("draw", paint)
    area.connect("button-press-event", resize)
    window.add(area)
elif sys.argv[1:] == ["--verify-typing"]:
    # GTK reports an active toplevel even when a layer owns the keyboard.
    # Require real text and the app-local shortcut after the launcher exits.
    entry = Gtk.Entry()

    def check_shortcut(_entry, event):
        if (event.keyval == Gdk.KEY_space and event.state & Gdk.ModifierType.CONTROL_MASK
                and entry.get_text() == "zxqw"):
            Path("/tmp/other-input").touch()
            return True
        return False

    entry.connect("key-press-event", check_shortcut)
    window.add(entry)
    window.set_focus(entry)


window.connect("notify::is-active", mark_active)
window.connect("destroy", Gtk.main_quit)
window.show_all()
if limit:
    def set_hints(_clock, unbounded):
        if not window.is_active():
            return
        geometry = Gdk.Geometry()
        geometry.min_width, geometry.min_height = 200, 120
        geometry.max_width, geometry.max_height = (axis or unbounded for axis in limit)
        window.get_window().set_geometry_hints(
            geometry, Gdk.WindowHints.MIN_SIZE | Gdk.WindowHints.MAX_SIZE)

    # In xdg-shell a zero maximum means unbounded, but GTK 3 interprets it
    # literally when allocating the next frame. Send zero on every surface
    # commit, then let GTK accept sizes larger than our virtual screen.
    clock = window.get_frame_clock()
    clock.connect("before-paint", set_hints, 0)
    clock.connect_after("after-paint", set_hints, 2000)
Gtk.main()
