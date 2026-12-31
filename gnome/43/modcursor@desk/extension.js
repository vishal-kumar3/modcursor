/* GNOME Shell 42-44 (GJS imports). Debian 12 ships Shell 43. */
'use strict';

const { Clutter, Cogl, Gio, GLib, Meta, St } = imports.gi;
const Main = imports.ui.main;

const IFACE = `
<node>
  <interface name="org.modcursor.Gnome">
    <method name="Ping">
      <arg type="s" direction="out" name="pong"/>
    </method>
    <method name="GetPointer">
      <arg type="i" direction="out" name="x"/>
      <arg type="i" direction="out" name="y"/>
      <arg type="u" direction="out" name="buttons"/>
      <arg type="u" direction="out" name="pressed"/>
      <arg type="d" direction="out" name="scroll"/>
    </method>
    <method name="GetScreen">
      <arg type="i" direction="out" name="width"/>
      <arg type="i" direction="out" name="height"/>
    </method>
    <method name="Present">
      <arg type="i" direction="in" name="x"/>
      <arg type="i" direction="in" name="y"/>
      <arg type="ay" direction="in" name="png"/>
    </method>
    <method name="Hide"/>
    <method name="SetCursorHidden">
      <arg type="b" direction="in" name="hidden"/>
    </method>
  </interface>
</node>`;

class OverlayService {
    constructor(ext) {
        this._ext = ext;
    }

    Ping() {
        return 'modcursor-gnome';
    }

    GetPointer() {
        return this._ext.getPointer();
    }

    GetScreen() {
        return [global.stage.width, global.stage.height];
    }

    PresentAsync([x, y, png], invocation) {
        this._ext.watchClient(invocation.get_sender());
        this._ext.present(x, y, png);
        invocation.return_value(null);
    }

    Hide() {
        this._ext.hide();
    }

    SetCursorHiddenAsync([hidden], invocation) {
        this._ext.watchClient(invocation.get_sender());
        this._ext.setCursorHidden(hidden);
        invocation.return_value(null);
    }
}

class Extension {
    enable() {
        this._scroll = 0;
        this._pressed = 0;
        this._sampledButtons = 0;
        this._hidden = false;
        this._hideId = 0;
        this._actor = new St.Bin({
            reactive: false,
            can_focus: false,
            track_hover: false,
            style: 'background-color: transparent;',
        });
        this._image = new Clutter.Image();
        this._actor.set_content(this._image);
        this._actor.set_size(160, 160);
        Main.layoutManager.addTopChrome(this._actor, { affectsInputRegion: false });

        // This only observes events dispatched to the Shell stage. Mutter does
        // not forward application-window input events to extension actors.
        this._captured = global.stage.connect('captured-event', (_a, event) => {
            const type = event.type();
            if (type === Clutter.EventType.BUTTON_PRESS || type === Clutter.EventType.BUTTON_RELEASE) {
                const down = type === Clutter.EventType.BUTTON_PRESS;
                const b = event.get_button();
                if (down && b === 1) this._pressed |= 1;
                if (down && b === 3) this._pressed |= 2;
                if (down && b === 2) this._pressed |= 4;
            } else if (type === Clutter.EventType.SCROLL) {
                const dir = event.get_scroll_direction();
                // Discrete and smooth are alternatives on one event; handle
                // only the matching representation.
                if (dir === Clutter.ScrollDirection.UP) this._scroll += 1;
                else if (dir === Clutter.ScrollDirection.DOWN) this._scroll -= 1;
                else if (dir === Clutter.ScrollDirection.SMOOTH) {
                    const [, dy] = event.get_scroll_delta();
                    this._scroll -= dy;
                }
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._buttonPollId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 8, () => {
            this._sampleButtons();
            return GLib.SOURCE_CONTINUE;
        });

        this._service = new OverlayService(this);
        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, this._service);
        this._dbus.export(Gio.DBus.session, '/org/modcursor/Gnome');
        this._nameId = Gio.bus_own_name(
            Gio.BusType.SESSION,
            'org.modcursor.Gnome',
            Gio.BusNameOwnerFlags.REPLACE,
            null,
            null,
            null
        );
    }

    disable() {
        if (this._buttonPollId) {
            GLib.source_remove(this._buttonPollId);
            this._buttonPollId = 0;
        }
        if (this._captured) {
            global.stage.disconnect(this._captured);
            this._captured = 0;
        }
        this.setCursorHidden(false);
        this._unwatchClient();
        if (this._dbus) {
            this._dbus.unexport();
            this._dbus = null;
        }
        if (this._nameId) {
            Gio.bus_unown_name(this._nameId);
            this._nameId = 0;
        }
        if (this._actor) {
            Main.layoutManager.removeChrome(this._actor);
            this._actor.destroy();
            this._actor = null;
        }
    }

    // A daemon that dies without cleaning up must not leave the cat on screen
    // or the pointer hidden.
    watchClient(name) {
        if (this._client === name) return;
        this._unwatchClient();
        this._client = name;
        this._watchId = Gio.bus_watch_name(
            Gio.BusType.SESSION,
            name,
            Gio.BusNameWatcherFlags.NONE,
            null,
            () => {
                this.hide();
                this.setCursorHidden(false);
                this._unwatchClient();
            }
        );
    }

    _unwatchClient() {
        if (this._watchId) Gio.bus_unwatch_name(this._watchId);
        this._watchId = 0;
        this._client = null;
    }

    hide() {
        if (this._actor) this._actor.hide();
    }

    getPointer() {
        const [x, y, mods] = global.get_pointer();
        let buttons = 0;
        if (mods & Clutter.ModifierType.BUTTON1_MASK) buttons |= 1;
        if (mods & Clutter.ModifierType.BUTTON3_MASK) buttons |= 2;
        if (mods & Clutter.ModifierType.BUTTON2_MASK) buttons |= 4;
        const pressed = this._pressed;
        this._pressed = 0;
        const scroll = this._scroll;
        this._scroll = 0;
        return [Math.round(x), Math.round(y), buttons, pressed, scroll];
    }

    _sampleButtons() {
        const [, , mods] = global.get_pointer();
        let buttons = 0;
        if (mods & Clutter.ModifierType.BUTTON1_MASK) buttons |= 1;
        if (mods & Clutter.ModifierType.BUTTON3_MASK) buttons |= 2;
        if (mods & Clutter.ModifierType.BUTTON2_MASK) buttons |= 4;
        this._pressed |= buttons & ~this._sampledButtons;
        this._sampledButtons = buttons;
    }

    present(x, y, png) {
        if (!this._actor) return;
        try {
            const bytes = GLib.Bytes.new(png);
            const stream = Gio.MemoryInputStream.new_from_bytes(bytes);
            const pixbuf = imports.gi.GdkPixbuf.Pixbuf.new_from_stream(stream, null);
            const w = pixbuf.get_width();
            const h = pixbuf.get_height();
            const pixels = pixbuf.get_pixels();
            const format = pixbuf.get_has_alpha()
                ? Cogl.PixelFormat.RGBA_8888
                : Cogl.PixelFormat.RGB_888;
            this._image.set_data(pixels, format, w, h, pixbuf.get_rowstride());
            this._actor.set_size(w, h);
            this._actor.set_position(x, y);
            this._actor.show();
        } catch (e) {
            log(`modcursor present failed: ${e}`);
        }
    }

    setCursorHidden(hidden) {
        if (hidden === this._hidden) return;
        this._hidden = hidden;
        const tracker = Meta.CursorTracker.get_for_display(global.display);
        if (this._hideId) {
            GLib.source_remove(this._hideId);
            this._hideId = 0;
        }
        if (hidden) {
            tracker.set_pointer_visible(false);
            this._hideId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 250, () => {
                if (!this._hidden) return GLib.SOURCE_REMOVE;
                tracker.set_pointer_visible(false);
                return GLib.SOURCE_CONTINUE;
            });
        } else {
            tracker.set_pointer_visible(true);
        }
    }
}

function init() {
    return new Extension();
}
