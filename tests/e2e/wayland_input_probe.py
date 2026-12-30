#!/usr/bin/env python3
import gi

gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gtk


window = Gtk.Window(title="catcursor-wayland-input-probe")
window.set_default_size(700, 500)
window.fullscreen()
window.add_events(
    Gdk.EventMask.BUTTON_PRESS_MASK
    | Gdk.EventMask.BUTTON_RELEASE_MASK
    | Gdk.EventMask.SCROLL_MASK
)


def button_event(_widget, event):
    kind = "ButtonPress" if event.type == Gdk.EventType.BUTTON_PRESS else "ButtonRelease"
    print(f"{kind} {event.button}", flush=True)
    return False


def scroll_event(_widget, event):
    print(f"Scroll {event.direction}", flush=True)
    return False


window.connect("button-press-event", button_event)
window.connect("button-release-event", button_event)
window.connect("scroll-event", scroll_event)
window.connect("destroy", Gtk.main_quit)
window.show_all()
window.present()
print("READY", flush=True)
Gtk.main()
