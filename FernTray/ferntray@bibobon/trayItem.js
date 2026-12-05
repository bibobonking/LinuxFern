// One tray icon: mirrors a StatusNotifierItem and handles its clicks.
import Clutter from 'gi://Clutter';
import GdkPixbuf from 'gi://GdkPixbuf';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import * as DND from 'resource:///org/gnome/shell/ui/dnd.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

import {scaleTo} from './animations.js';
import {DBusMenu} from './dbusMenu.js';

const ITEM_IFACE = 'org.kde.StatusNotifierItem';
const ICON_SIZE = 18;
const FALLBACK_ICON = 'application-x-executable-symbolic';

function call(busName, path, iface, method, params, cancellable) {
    return new Promise((resolve, reject) => {
        Gio.DBus.session.call(busName, path, iface, method, params, null,
            Gio.DBusCallFlags.NONE, 3000, cancellable,
            (connection, result) => {
                try {
                    resolve(connection.call_finish(result));
                } catch (e) {
                    reject(e);
                }
            });
    });
}

// Finds "<name>.svg|png" inside an app-provided icon theme directory.
function findIconFile(dirPath, name, depth = 0) {
    for (const ext of ['svg', 'png']) {
        const path = GLib.build_filenamev([dirPath, `${name}.${ext}`]);
        if (GLib.file_test(path, GLib.FileTest.EXISTS))
            return path;
    }
    if (depth >= 3)
        return null;

    try {
        const children = Gio.File.new_for_path(dirPath).enumerate_children(
            'standard::name,standard::type', Gio.FileQueryInfoFlags.NONE, null);
        let info;
        while ((info = children.next_file(null))) {
            if (info.get_file_type() !== Gio.FileType.DIRECTORY)
                continue;
            const found = findIconFile(
                GLib.build_filenamev([dirPath, info.get_name()]), name, depth + 1);
            if (found)
                return found;
        }
    } catch {
        // Unreadable or missing directory: fall back to other icon sources.
    }
    return null;
}

// SNI pixmaps are a list of [width, height, ARGB bytes].
function pixmapToIcon(pixmaps) {
    const valid = (pixmaps ?? []).filter(
        ([w, h, data]) => w > 0 && h > 0 && data.length >= w * h * 4);
    if (valid.length === 0)
        return null;

    valid.sort((a, b) => a[0] - b[0]);
    const [width, height, argb] = valid.find(p => p[0] >= ICON_SIZE * 2) ?? valid.at(-1);
    const rgba = new Uint8Array(width * height * 4);
    for (let i = 0; i < rgba.length; i += 4) {
        rgba[i] = argb[i + 1];
        rgba[i + 1] = argb[i + 2];
        rgba[i + 2] = argb[i + 3];
        rgba[i + 3] = argb[i];
    }

    const pixbuf = GdkPixbuf.Pixbuf.new_from_bytes(new GLib.Bytes(rgba),
        GdkPixbuf.Colorspace.RGB, true, 8, width, height, width * 4);
    const [ok, png] = pixbuf.save_to_bufferv('png', [], []);
    return ok ? new Gio.BytesIcon({bytes: new GLib.Bytes(png)}) : null;
}

export const TrayItem = GObject.registerClass({
    Signals: {'ready': {}, 'visibility-changed': {}},
}, class FernTrayItem extends St.Button {
    _init(tray, id, busName, path) {
        super._init({
            style_class: 'ferntray-item',
            reactive: true,
            can_focus: true,
            track_hover: true,
            button_mask: St.ButtonMask.ONE | St.ButtonMask.TWO | St.ButtonMask.THREE,
        });

        this._tray = tray;
        this._busName = busName;
        this._path = path;
        this._props = {};
        this._cancellable = new Gio.Cancellable();
        this.itemId = id;
        this.key = null;
        this.passive = false;

        this._icon = new St.Icon({icon_name: FALLBACK_ICON, icon_size: ICON_SIZE});
        this._icon.set_pivot_point(0.5, 0.5);
        this.set_child(this._icon);
        // The icon lifts on hover and squishes while pressed.
        const react = () => scaleTo(this._icon, this.pressed ? 0.8 : this.hover ? 1.18 : 1);
        this.connect('notify::hover', react);
        this.connect('notify::pressed', react);

        this._delegate = this;
        this._draggable = DND.makeDraggable(this);
        this._draggable.connect('drag-begin', () => {
            this.opacity = 80;
            this._tray.dragBegan(this);
        });
        this._draggable.connect('drag-end', () => {
            this.opacity = 255;
            this._tray.dragEnded();
        });

        this.connect('clicked', (_actor, button) => this._clicked(button));
        this.connect('scroll-event', (_actor, event) => this._scrolled(event));
        this.connect('notify::hover', () => this._tray.showTooltip(this, this.hover));
        this.connect('destroy', () => this._onDestroy());

        // NewIcon, NewStatus, ... and PropertiesChanged all just trigger a re-read.
        this._signalIds = [ITEM_IFACE, 'org.freedesktop.DBus.Properties'].map(iface =>
            Gio.DBus.session.signal_subscribe(busName, iface, null, path, null,
                Gio.DBusSignalFlags.NONE, () => this._queueRefresh()));

        this._refresh();
    }

    get title() {
        const tooltip = this._props.ToolTip?.[2];
        return tooltip || this._props.Title || this._props.Id || '';
    }

    // DND uses these to build the icon that follows the pointer.
    getDragActor() {
        const icon = new St.Icon({
            style_class: 'ferntray-drag-icon',
            gicon: this._icon.gicon,
            icon_name: this._icon.gicon ? null : this._icon.icon_name,
            icon_size: ICON_SIZE,
        });
        // Looks "picked up" while it follows the pointer.
        icon.set_pivot_point(0.5, 0.5);
        icon.set_scale(1.35, 1.35);
        return icon;
    }

    getDragActorSource() {
        return this._icon;
    }

    _queueRefresh() {
        if (this._refreshId)
            return;
        this._refreshId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 80, () => {
            this._refreshId = 0;
            this._refresh();
            return GLib.SOURCE_REMOVE;
        });
    }

    async _refresh() {
        try {
            const reply = await call(this._busName, this._path,
                'org.freedesktop.DBus.Properties', 'GetAll',
                new GLib.Variant('(s)', [ITEM_IFACE]), this._cancellable);
            if (this._cancellable.is_cancelled())
                return;

            const props = {};
            const [raw] = reply.deepUnpack();
            for (const [name, value] of Object.entries(raw))
                props[name] = value.recursiveUnpack();
            this._props = props;

            const wasAttention = this._attention;
            this._attention = props.Status === 'NeedsAttention';
            this._updateIcon();
            if (this._attention && !wasAttention)
                this._pulse();
            const passive = props.Status === 'Passive';
            const changed = passive !== this.passive;
            this.passive = passive;
            this.accessible_name = this.title;

            if (this.key === null) {
                const key = await this._makeKey();
                if (this._cancellable.is_cancelled())
                    return;
                this.key = key;
                this.emit('ready');
            } else if (changed) {
                this.emit('visibility-changed');
            }
        } catch (e) {
            if (!this._cancellable.is_cancelled())
                console.warn(`FernTray: cannot read ${this.itemId}: ${e.message}`);
        }
    }

    // A name that stays the same across restarts, used to remember the position.
    async _makeKey() {
        const id = this._props.Id || this._path;
        // Electron/Chromium apps all use generic ids, so add the process name.
        if (!/^chrome_status_icon/.test(id))
            return id;

        try {
            const reply = await call('org.freedesktop.DBus', '/org/freedesktop/DBus',
                'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
                new GLib.Variant('(s)', [this._busName]), this._cancellable);
            const [pid] = reply.deepUnpack();
            const [, bytes] = GLib.file_get_contents(`/proc/${pid}/comm`);
            return `${id}:${new TextDecoder().decode(bytes).trim()}`;
        } catch {
            return `${id}:${this._props.Title ?? ''}`;
        }
    }

    _updateIcon() {
        const attention = this._props.Status === 'NeedsAttention';
        const name = (attention && this._props.AttentionIconName) || this._props.IconName;
        const pixmaps = attention && this._props.AttentionIconPixmap?.length
            ? this._props.AttentionIconPixmap : this._props.IconPixmap;
        const themePath = this._props.IconThemePath;

        let file = null;
        if (name?.startsWith('/'))
            file = name;
        else if (name && themePath)
            file = findIconFile(themePath, name);

        let gicon = file ? new Gio.FileIcon({file: Gio.File.new_for_path(file)}) : null;
        if (!gicon && name && !name.startsWith('/'))
            gicon = new Gio.ThemedIcon({name});
        const pixmapIcon = !file ? pixmapToIcon(pixmaps) : null;
        // Prefer the themed name; use the pixmap if the theme does not have it.
        if (pixmapIcon && (!name || !new St.IconTheme().has_icon(name)))
            gicon = pixmapIcon;

        this._icon.fallback_icon_name = FALLBACK_ICON;
        if (gicon)
            this._icon.gicon = gicon;
        else
            this._icon.icon_name = FALLBACK_ICON;
    }

    _pulse() {
        this._icon.ease({
            scale_x: 1.4,
            scale_y: 1.4,
            duration: 220,
            mode: Clutter.AnimationMode.EASE_IN_OUT_QUAD,
            repeatCount: 5,
            autoReverse: true,
            onStopped: () => this._icon?.set_scale(1, 1),
        });
    }

    _clicked(button) {
        this._tray.showTooltip(this, false);
        if (button === Clutter.BUTTON_PRIMARY)
            this._activate();
        else if (button === Clutter.BUTTON_MIDDLE)
            this._invoke('SecondaryActivate').then(() => this._tray.closePopup()).catch(() => {});
        else if (button === Clutter.BUTTON_SECONDARY)
            this._openMenu();
    }

    async _activate() {
        if (this._props.ItemIsMenu) {
            this._openMenu();
            return;
        }
        try {
            await this._invoke('Activate');
            this._tray.closePopup();
        } catch {
            // AppIndicator items have no Activate method, only a menu.
            if (!this._cancellable.is_cancelled())
                this._openMenu();
        }
    }

    _invoke(method) {
        const [x, y] = this.get_transformed_position();
        return call(this._busName, this._path, ITEM_IFACE, method,
            new GLib.Variant('(ii)', [Math.round(x), Math.round(y)]), this._cancellable);
    }

    _scrolled(event) {
        // Let a long tray scroll instead of sending the wheel to the app.
        if (this._tray.isScrollable(this))
            return Clutter.EVENT_PROPAGATE;

        const direction = event.get_scroll_direction();
        const steps = {
            [Clutter.ScrollDirection.UP]: [-120, 'vertical'],
            [Clutter.ScrollDirection.DOWN]: [120, 'vertical'],
            [Clutter.ScrollDirection.LEFT]: [-120, 'horizontal'],
            [Clutter.ScrollDirection.RIGHT]: [120, 'horizontal'],
        }[direction];
        if (!steps)
            return Clutter.EVENT_PROPAGATE;

        call(this._busName, this._path, ITEM_IFACE, 'Scroll',
            new GLib.Variant('(is)', steps), this._cancellable).catch(() => {});
        return Clutter.EVENT_STOP;
    }

    _openMenu() {
        const path = this._props.Menu;
        if (!path || path === '/' || path === '/NO_DBUSMENU') {
            this._invoke('ContextMenu').catch(() => {});
            return;
        }

        if (!this._menu) {
            const [, y] = this.get_transformed_position();
            const side = y < global.stage.height / 2 ? St.Side.TOP : St.Side.BOTTOM;
            this._menu = new PopupMenu.PopupMenu(this, 0.5, side);
            Main.uiGroup.add_child(this._menu.actor);
            this._menu.actor.hide();
            this._menuManager = new PopupMenu.PopupMenuManager(this);
            this._menuManager.addMenu(this._menu);
            this._dbusMenu = new DBusMenu(this._busName, path, this._menu,
                () => this._tray.closePopup());
        }

        if (this._menu.isOpen) {
            this._menu.close(true);
            return;
        }
        Main.uiGroup.set_child_above_sibling(this._menu.actor, null);
        this._dbusMenu.open().catch(e => {
            console.warn(`FernTray: cannot open menu of ${this.itemId}: ${e.message}`);
        });
    }

    closeMenu() {
        this._menu?.close(false);
    }

    destroyMenu() {
        this._dbusMenu?.destroy();
        this._menu?.destroy();
        this._dbusMenu = this._menu = this._menuManager = null;
    }

    _onDestroy() {
        this._cancellable.cancel();
        this._icon = null;
        if (this._refreshId)
            GLib.source_remove(this._refreshId);
        this._refreshId = 0;
        this._signalIds.forEach(id => Gio.DBus.session.signal_unsubscribe(id));
        this._tray.showTooltip(this, false);
        // The menu is anchored to this actor, so tear it down on the next idle.
        const menu = this._menu, dbusMenu = this._dbusMenu;
        this._menu = this._dbusMenu = null;
        dbusMenu?.destroy();
        if (menu) {
            menu.close(false);
            GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
                menu.destroy();
                return GLib.SOURCE_REMOVE;
            });
        }
    }
});
