// Renders a com.canonical.dbusmenu tree as a GNOME Shell popup menu.
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

const MENU_IFACE = 'com.canonical.dbusmenu';

export class DBusMenu {
    constructor(busName, path, menu, onActivated) {
        this._busName = busName;
        this._path = path;
        this._menu = menu;
        this._onActivated = onActivated;
        this._cancellable = new Gio.Cancellable();

        this._signalId = Gio.DBus.session.signal_subscribe(
            busName, MENU_IFACE, null, path, null, Gio.DBusSignalFlags.NONE,
            () => {
                if (this._menu.isOpen)
                    this._queueReload();
            });
    }

    async open() {
        // AboutToShow lets the app refresh its menu; many apps do not implement it.
        await this._call('AboutToShow', new GLib.Variant('(i)', [0])).catch(() => {});
        await this._reload();
        if (!this._cancellable.is_cancelled() && !this._menu.isEmpty())
            this._menu.open(true);
    }

    _queueReload() {
        if (this._reloadId)
            return;
        this._reloadId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 100, () => {
            this._reloadId = 0;
            this._reload().catch(e => this._report(e));
            return GLib.SOURCE_REMOVE;
        });
    }

    async _reload() {
        const reply = await this._call('GetLayout',
            new GLib.Variant('(iias)', [0, -1, []]));
        if (this._cancellable.is_cancelled())
            return;

        const root = reply.get_child_value(1).recursiveUnpack();
        this._menu.removeAll();
        this._build(this._menu, root[2], 0);
    }

    _build(menu, children, depth) {
        for (const [id, props, subChildren] of children) {
            if (props.visible === false)
                continue;

            if (props.type === 'separator') {
                menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
                continue;
            }

            // Drop mnemonic underscores; "__" is a literal underscore.
            const label = (props.label ?? '').replace(/_(.)/g, '$1');

            if (props['children-display'] === 'submenu') {
                if (depth === 0) {
                    const sub = new PopupMenu.PopupSubMenuMenuItem(label);
                    sub.setSensitive(props.enabled !== false);
                    this._build(sub.menu, subChildren, depth + 1);
                    menu.addMenuItem(sub);
                } else {
                    // GNOME menus cannot nest deeper, so show these as a section.
                    menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem(label));
                    this._build(menu, subChildren, depth + 1);
                }
                continue;
            }

            const item = new PopupMenu.PopupMenuItem(label);
            item.setSensitive(props.enabled !== false);

            if (props['toggle-type']) {
                const on = props['toggle-state'] === 1;
                const mark = props['toggle-type'] === 'radio'
                    ? PopupMenu.Ornament.DOT : PopupMenu.Ornament.CHECK;
                item.setOrnament(on ? mark : PopupMenu.Ornament.NONE);
            }

            item.connect('activate', () => {
                this._call('Event', new GLib.Variant('(isvu)', [
                    id, 'clicked', new GLib.Variant('i', 0),
                    Math.floor(GLib.get_monotonic_time() / 1000) % 0xffffffff,
                ])).catch(e => this._report(e));
                this._onActivated();
            });
            menu.addMenuItem(item);
        }
    }

    _call(method, params) {
        return new Promise((resolve, reject) => {
            Gio.DBus.session.call(
                this._busName, this._path, MENU_IFACE, method, params, null,
                Gio.DBusCallFlags.NONE, 3000, this._cancellable,
                (connection, result) => {
                    try {
                        resolve(connection.call_finish(result));
                    } catch (e) {
                        reject(e);
                    }
                });
        });
    }

    _report(e) {
        if (!this._cancellable.is_cancelled())
            console.warn(`FernTray: menu error: ${e.message}`);
    }

    destroy() {
        this._cancellable.cancel();
        if (this._reloadId)
            GLib.source_remove(this._reloadId);
        this._reloadId = 0;
        Gio.DBus.session.signal_unsubscribe(this._signalId);
    }
}
