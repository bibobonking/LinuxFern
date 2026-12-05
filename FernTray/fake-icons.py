#!/usr/bin/env python3
"""One fake tray icon for testing: fake-icons.py NAME RRGGBB"""
from gi.repository import Gio, GLib
import sys

name, color = sys.argv[1], int(sys.argv[2], 16)

ITEM_XML = """<node><interface name="org.kde.StatusNotifierItem">
  <property name="Id" type="s" access="read"/>
  <property name="Title" type="s" access="read"/>
  <property name="Status" type="s" access="read"/>
  <property name="IconPixmap" type="a(iiay)" access="read"/>
  <property name="Menu" type="o" access="read"/>
  <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
</interface></node>"""

MENU_XML = """<node><interface name="com.canonical.dbusmenu">
  <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
  <method name="GetLayout">
    <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
    <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
  </method>
  <method name="Event">
    <arg type="i" direction="in"/><arg type="s" direction="in"/>
    <arg type="v" direction="in"/><arg type="u" direction="in"/>
  </method>
</interface></node>"""


def circle():
    """32x32 ARGB filled circle."""
    on = bytes([255, color >> 16 & 255, color >> 8 & 255, color & 255])
    return b"".join(
        on if (x - 15.5) ** 2 + (y - 15.5) ** 2 <= 225 else bytes(4)
        for y in range(32) for x in range(32))


PROPS = {
    "Id": GLib.Variant("s", f"fake-{name.lower()}"),
    "Title": GLib.Variant("s", name),
    "Status": GLib.Variant("s", "Active"),
    "IconPixmap": GLib.Variant("a(iiay)", [(32, 32, circle())]),
    "Menu": GLib.Variant("o", "/Menu"),
}


def entry(item_id, props, children=()):
    return GLib.Variant("(ia{sv}av)", (item_id, props, list(children)))


def label(text):
    return {"label": GLib.Variant("s", text)}


def on_call(_bus, _sender, _path, _iface, method, args, invocation):
    if method == "Activate":
        print(f"[{name}] left click", flush=True)
        invocation.return_value(None)
    elif method == "Event":
        print(f"[{name}] menu item {args[0]} clicked", flush=True)
        invocation.return_value(None)
    elif method == "AboutToShow":
        invocation.return_value(GLib.Variant("(b)", (False,)))
    elif method == "GetLayout":
        more = label("More")
        more["children-display"] = GLib.Variant("s", "submenu")
        children = [
            entry(1, label(f"Open {name}")),
            entry(2, {"type": GLib.Variant("s", "separator")}),
            entry(3, more, [entry(4, label("Submenu item"))]),
        ]
        invocation.return_value(
            GLib.Variant("(u(ia{sv}av))", (1, (0, {}, children))))


bus = Gio.bus_get_sync(Gio.BusType.SESSION)
bus.register_object("/StatusNotifierItem",
                    Gio.DBusNodeInfo.new_for_xml(ITEM_XML).interfaces[0],
                    on_call, lambda *a: PROPS[a[4]], None)
bus.register_object("/Menu",
                    Gio.DBusNodeInfo.new_for_xml(MENU_XML).interfaces[0],
                    on_call, None, None)


def register(*_):
    bus.call("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher",
             "org.kde.StatusNotifierWatcher", "RegisterStatusNotifierItem",
             GLib.Variant("(s)", ("/StatusNotifierItem",)),
             None, Gio.DBusCallFlags.NONE, -1, None, None)


Gio.bus_watch_name_on_connection(bus, "org.kde.StatusNotifierWatcher",
                                 Gio.BusNameWatcherFlags.NONE, register, None)
GLib.MainLoop().run()
