"""Independent GTK client to prove shortcuts work with a different focused app."""
import os
from pathlib import Path

assert os.getenv("HOME") == "/case/fixture/home"
assert os.getenv("XDG_RUNTIME_DIR", "").startswith("/case/fixture/runtime/aster.")
import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

window = Gtk.Window(title="Editor")
window.set_default_size(480, 320)

def mark_active(widget, _property):
    if widget.is_active():
        Path("/tmp/other-active").touch()

window.connect("notify::is-active", mark_active)
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
