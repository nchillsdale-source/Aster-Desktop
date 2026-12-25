"""A separate GTK client for the nested shortcut and window-resize checks."""
import os
from pathlib import Path
import sys

assert os.getenv("HOME") == "/case/fixture/home"
assert os.getenv("XDG_RUNTIME_DIR", "").startswith("/case/fixture/runtime/aster.")
import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

window = Gtk.Window(title="Editor")
window.set_default_size(480, 320)


def mark_active(widget, _property):
    if widget.is_active():
        Path("/tmp/other-active").touch()


if sys.argv[1:] == ["--resize"]:
    # Give the test a known solid surface to find even if the compositor
    # chooses a new position for its windows. No input is sent to the host.
    window.set_decorated(False)
    window.set_default_size(1080, 550)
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


window.connect("notify::is-active", mark_active)
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
