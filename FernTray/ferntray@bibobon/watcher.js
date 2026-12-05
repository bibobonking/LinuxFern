// StatusNotifierWatcher: the D-Bus service apps register their tray icons with.
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

const WATCHER_NAME = 'org.kde.StatusNotifierWatcher';
const WATCHER_PATH = '/StatusNotifierWatcher';
const DEFAULT_ITEM_PATH = '/StatusNotifierItem';

const WATCHER_XML = `
<node>
  <interface name="org.kde.StatusNotifierWatcher">
    <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
    <method name="RegisterStatusNotifierHost"><arg type="s" direction="in"/></method>
    <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
    <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
    <property name="ProtocolVersion" type="i" access="read"/>
    <signal name="StatusNotifierItemRegistered"><arg type="s"/></signal>
    <signal name="StatusNotifierItemUnregistered"><arg type="s"/></signal>
    <signal name="StatusNotifierHostRegistered"/>
  </interface>
</node>`;

// Extensions run inside the shell process and all share Gio.DBus.session, so
// another tray extension that exports this object makes a shared export fail
// with "An object is already exported". A private connection to the same bus
// keeps the two apart, whatever the other extension does.
function openConnection() {
    try {
        const address = Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION, null);
        return Gio.DBusConnection.new_for_address_sync(address,
            Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT |
            Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, null, null);
    } catch (e) {
        console.warn(`FernTray: no private bus connection: ${e.message}`);
        return Gio.DBus.session;
    }
}

export class StatusNotifierWatcher {
    constructor({onAdded, onRemoved, onNameLost, onReady}) {
        this._onAdded = onAdded;
        this._onRemoved = onRemoved;
        this._onNameLost = onNameLost;
        this._onReady = onReady;
        this._items = new Map(); // id -> {busName, path, watchId}
        this._cancellable = new Gio.Cancellable();
        this._connection = openConnection();
        this._private = this._connection !== Gio.DBus.session;
        this._active = false;
        this._ownerId = 0;
        this._ownsName = false;
        this._nameWatchId = 0;
        this._toldBusy = false;

        this._dbus = Gio.DBusExportedObject.wrapJSObject(WATCHER_XML, this);
        try {
            this._dbus.export(this._connection, WATCHER_PATH);
        } catch (e) {
            console.warn(`FernTray: cannot export the tray service: ${e.message}`);
        }

        // Do not steal the name: two hosts would both show every icon. Only
        // take it when it is free, and try again when the other host leaves.
        this._nameWatchId = Gio.bus_watch_name_on_connection(
            this._connection, WATCHER_NAME, Gio.BusNameWatcherFlags.NONE,
            () => this._checkName(), () => this._checkName());
        this._checkName();
    }

    get RegisteredStatusNotifierItems() {
        return [...this._items.keys()];
    }

    get IsStatusNotifierHostRegistered() {
        return this._active;
    }

    get ProtocolVersion() {
        return 0;
    }

    get active() {
        return this._active;
    }

    RegisterStatusNotifierItemAsync([service], invocation) {
        if (!this._active) {
            invocation.return_value(null);
            return;
        }
        // Apps pass either a bus name or (libappindicator) an object path. Items
        // are always tracked by the sender's unique name, to avoid duplicates.
        this._add(invocation.get_sender(),
            service.startsWith('/') ? service : DEFAULT_ITEM_PATH);
        invocation.return_value(null);
    }

    RegisterStatusNotifierHostAsync(_params, invocation) {
        invocation.return_value(null);
    }

    async _checkName() {
        if (this._cancellable.is_cancelled() || this._ownsName)
            return;

        let owner = true;
        try {
            const reply = await this._call('org.freedesktop.DBus',
                '/org/freedesktop/DBus', 'org.freedesktop.DBus', 'NameHasOwner',
                new GLib.Variant('(s)', [WATCHER_NAME]));
            [owner] = reply.deepUnpack();
        } catch (e) {
            if (!this._cancellable.is_cancelled())
                console.warn(`FernTray: cannot check the tray service: ${e.message}`);
        }
        // The name may have become ours while the call was in flight.
        if (this._cancellable.is_cancelled() || this._ownsName)
            return;

        if (owner)
            this._standDown();
        else
            this._ownName();
    }

    _ownName() {
        if (this._ownerId || this._ownsName || this._cancellable.is_cancelled())
            return;

        this._ownerId = Gio.bus_own_name_on_connection(
            this._connection, WATCHER_NAME, Gio.BusNameOwnerFlags.ALLOW_REPLACEMENT,
            () => {
                this._ownsName = true;
                this._start();
            },
            () => {
                // Someone else has it, or took it away from us.
                this._ownsName = false;
                this._ownerId = 0;
                this._standDown();
            });
    }

    _start() {
        if (this._active)
            return;
        this._active = true;
        this._toldBusy = false;
        this._dbus.emit_signal('StatusNotifierHostRegistered', null);
        console.log('FernTray: tray service is ready');
        this._onReady();
        this._findExistingItems();
    }

    _standDown() {
        if (this._active) {
            this._active = false;
            for (const id of [...this._items.keys()])
                this._remove(id);
        }
        if (this._toldBusy)
            return;
        this._toldBusy = true;
        this._onNameLost();
    }

    // Picks up icons of apps that were already running before FernTray started,
    // including apps that never register again on their own.
    async _findExistingItems() {
        try {
            const [names] = (await this._call('org.freedesktop.DBus',
                '/org/freedesktop/DBus', 'org.freedesktop.DBus', 'ListNames', null))
                .deepUnpack();
            const own = this._connection.get_unique_name();
            names.filter(n => n.startsWith(':') && n !== own)
                .forEach(n => this._probe(n));
        } catch (e) {
            if (!this._cancellable.is_cancelled())
                console.warn(`FernTray: cannot list bus names: ${e.message}`);
        }
    }

    // Looks for item objects at the standard paths of one connection.
    async _probe(busName) {
        for (const root of [DEFAULT_ITEM_PATH, '/org/ayatana/NotificationItem']) {
            try {
                const [xml] = (await this._call(busName, root,
                    'org.freedesktop.DBus.Introspectable', 'Introspect', null)).deepUnpack();
                const node = Gio.DBusNodeInfo.new_for_xml(xml);
                if (node.interfaces.some(i => i.name === 'org.kde.StatusNotifierItem')) {
                    this._add(busName, root);
                } else if (root !== DEFAULT_ITEM_PATH) {
                    for (const child of node.nodes)
                        this._add(busName, `${root}/${child.path}`);
                }
            } catch {
                // This connection has no tray icon at this path.
            }
        }
    }

    _call(busName, path, iface, method, params) {
        return new Promise((resolve, reject) => {
            this._connection.call(busName, path, iface, method, params, null,
                Gio.DBusCallFlags.NO_AUTO_START, 1000, this._cancellable,
                (connection, result) => {
                    try {
                        resolve(connection.call_finish(result));
                    } catch (e) {
                        reject(e);
                    }
                });
        });
    }

    _add(busName, path) {
        const id = `${busName}${path}`;
        if (!this._active || this._cancellable.is_cancelled() || this._items.has(id))
            return;

        const item = {busName, path, watchId: 0};
        this._items.set(id, item);
        console.log(`FernTray: found icon ${id}`);
        item.watchId = Gio.bus_watch_name_on_connection(
            this._connection, busName, Gio.BusNameWatcherFlags.NONE,
            null, () => this._remove(id));

        this._dbus.emit_signal('StatusNotifierItemRegistered', new GLib.Variant('(s)', [id]));
        this._emitItemsChanged();
        this._onAdded(id, busName, path);
    }

    _remove(id) {
        const item = this._items.get(id);
        if (!item)
            return;

        Gio.bus_unwatch_name(item.watchId);
        this._items.delete(id);
        this._dbus.emit_signal('StatusNotifierItemUnregistered', new GLib.Variant('(s)', [id]));
        this._emitItemsChanged();
        this._onRemoved(id);
    }

    _emitItemsChanged() {
        this._dbus.emit_property_changed('RegisteredStatusNotifierItems',
            new GLib.Variant('as', this.RegisteredStatusNotifierItems));
    }

    destroy() {
        this._cancellable.cancel();
        if (this._nameWatchId) {
            Gio.bus_unwatch_name(this._nameWatchId);
            this._nameWatchId = 0;
        }
        for (const item of this._items.values())
            Gio.bus_unwatch_name(item.watchId);
        this._items.clear();
        if (this._ownerId)
            Gio.bus_unown_name(this._ownerId);
        this._ownerId = 0;
        this._ownsName = false;
        this._dbus.unexport();
        if (this._private) {
            try {
                this._connection.close(null);
            } catch {
                // Already closed.
            }
        }
        this._connection = null;
    }
}
