#!/usr/bin/env python3
"""Stand-in tray host: accepts the StatusNotifierItem and clicks its menu.

Creates /tmp/tray-ready once it owns the watcher name. Each line written to the
FIFO /tmp/tray-cmd is a menu label to click.
"""
import os
import threading

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

WATCHER = "org.kde.StatusNotifierWatcher"
items = []


class Watcher(dbus.service.Object):
    @dbus.service.method(WATCHER, in_signature="s", sender_keyword="sender")
    def RegisterStatusNotifierItem(self, service, sender=None):
        items.append(sender)
        print("registered", service, flush=True)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        return self.GetAll(interface)[name]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {
            "IsStatusNotifierHostRegistered": dbus.Boolean(True),
            "RegisteredStatusNotifierItems": dbus.Array(items, signature="s"),
            "ProtocolVersion": dbus.Int32(0),
        }


def click(label):
    obj = bus.get_object(items[-1], "/MenuBar")
    menu = dbus.Interface(obj, "com.canonical.dbusmenu")
    _, (_, _, children) = menu.GetLayout(0, -1, dbus.Array([], signature="s"))
    for ident, props, _ in children:
        if props.get("label") == label:
            menu.Event(ident, "clicked", dbus.Int32(0, variant_level=1), 0)
            print("clicked", label, flush=True)


def read_commands():
    while True:
        with open("/tmp/tray-cmd") as fifo:
            for line in fifo:
                GLib.idle_add(lambda text=line.strip(): click(text) and False)


dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName(WATCHER, bus)
watcher = Watcher(bus, "/StatusNotifierWatcher")
os.mkfifo("/tmp/tray-cmd")
threading.Thread(target=read_commands, daemon=True).start()
open("/tmp/tray-ready", "w").close()
GLib.MainLoop().run()
