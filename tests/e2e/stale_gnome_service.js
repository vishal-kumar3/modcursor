const Gio = imports.gi.Gio;
const GLib = imports.gi.GLib;

const xml = `
<node>
  <interface name="org.modcursor.Gnome">
    <method name="Ping">
      <arg type="s" direction="out"/>
    </method>
    <method name="GetPointer">
      <arg type="i" direction="out"/>
      <arg type="i" direction="out"/>
      <arg type="u" direction="out"/>
      <arg type="d" direction="out"/>
    </method>
    <method name="SetCursorHidden">
      <arg type="b" direction="in"/>
    </method>
    <method name="GetCursorHidden">
      <arg type="b" direction="out"/>
    </method>
    <method name="Present">
      <arg type="i" direction="in"/>
      <arg type="i" direction="in"/>
      <arg type="ay" direction="in"/>
    </method>
    <method name="Hide"/>
  </interface>
</node>`;

const service = {
    hidden: false,

    Ping() {
        return "pong";
    },

    GetPointer() {
        return [0, 0, 0, 0.0];
    },

    SetCursorHidden(hidden) {
        this.hidden = hidden;
    },

    GetCursorHidden() {
        return this.hidden;
    },

    Present() {},

    Hide() {},
};

const connection = Gio.bus_get_sync(Gio.BusType.SESSION, null);
const exported = Gio.DBusExportedObject.wrapJSObject(xml, service);
exported.export(connection, "/org/modcursor/Gnome");
Gio.bus_own_name_on_connection(
    connection,
    "org.modcursor.Gnome",
    Gio.BusNameOwnerFlags.NONE,
    null,
    null
);
new GLib.MainLoop(null, false).run();
