import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import {ExtensionState} from 'resource:///org/gnome/shell/misc/extensionUtils.js';
import * as DND from 'resource:///org/gnome/shell/ui/dnd.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {FAST, NORMAL, popIn, slideFrom} from './animations.js';
import {LayoutStore, PANEL, OVERFLOW} from './layoutStore.js';
import {TrayItem} from './trayItem.js';
import {StatusNotifierWatcher} from './watcher.js';

// ---- Settings ------------------------------------------------------------
// false: the arrow sits just left of the system menu.
// true:  the arrow sits in the far corner, so not even the system menu moves it.
const ARROW_IN_CORNER = false;
// Where an icon seen for the first time goes: PANEL or OVERFLOW.
const NEW_ICON_ZONE = PANEL;
// Icons per row in the overflow box.
const COLUMNS = 5;
// Rows shown in the overflow box before it starts to scroll.
const MAX_ROWS = 4;
// Icons shown on the panel; use the mouse wheel to see the others.
const MAX_PANEL_ICONS = 8;
// Extensions that also own the tray service, by display name, so the warning
// can say exactly what to turn off.
const TRAY_EXTENSIONS = {
    'appindicatorsupport@rgcjonas.gmail.com': 'AppIndicator Support',
    'ubuntu-appindicators@ubuntu.com': 'Ubuntu AppIndicators',
};
// --------------------------------------------------------------------------

// Set from code too, so the box is never see-through if a theme or the
// stylesheet fails to apply.
const BOX_STYLE = 'background-color: #2c2c2e; border: 1px solid #4a4a4e; ' +
    'border-radius: 12px; padding: 6px; color: #ffffff;';

class Tray {
    constructor(path) {
        this._path = path;
        this._items = new Map();
        this._store = new LayoutStore(NEW_ICON_ZONE);
        this._dragItem = null;
        // Panel icons scrolled past, counted from the arrow side.
        this._offset = 0;
        this._open = false;

        this._buildPanel();
        this._buildPopup();

        this._stageId = global.stage.connect('captured-event',
            (_stage, event) => this._onStageEvent(event));
        this._overviewId = Main.overview.connect('showing', () => this.closePopup());
        this._monitorsId = Main.layoutManager.connect('monitors-changed',
            () => this.closePopup());

        // Only one tray service can run at a time: if another extension owns
        // it, FernTray stays hidden until that extension is turned off.
        this._available = null;
        this._watcher = new StatusNotifierWatcher({
            onAdded: (id, busName, path) => this._addItem(id, busName, path),
            onRemoved: id => this._removeItem(id),
            onReady: () => this._setAvailable(true),
            onNameLost: () => this._setAvailable(false),
        });
    }

    _setAvailable(available) {
        if (available === this._available)
            return;
        this._available = available;
        this._box.visible = available;
        if (ARROW_IN_CORNER)
            this._arrow.visible = available;
        if (available)
            return;

        this.closePopup(false);
        const names = Object.entries(TRAY_EXTENSIONS)
            .filter(([uuid]) => Main.extensionManager?.lookup(uuid)?.state ===
                ExtensionState.ACTIVE)
            .map(([, name]) => name);
        Main.notify('FernTray', 'Only one tray can run at a time. ' +
            (names.length ? `Turn off ${names.join(' and ')}.` : 'Turn off the other tray extension.') +
            ' FernTray then starts automatically.');
    }

    // ---- UI ---------------------------------------------------------------

    _buildPanel() {
        // Layout: [icons][drop slot][arrow]. The panel's right box is anchored to
        // the screen edge, so new icons grow to the left and never move the arrow.
        this._box = new St.BoxLayout({style_class: 'ferntray-box', reactive: true});
        this._icons = new St.BoxLayout();
        this._slot = new St.Widget({
            style_class: 'ferntray-slot',
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        this._arrowIcon = new St.Icon({
            style_class: 'system-status-icon',
            gicon: Gio.icon_new_for_string(
                `${this._path}/icons/ferntray-chevron-down-symbolic.svg`),
        });
        this._arrowIcon.set_pivot_point(0.5, 0.5);
        this._arrow = new St.Button({
            style_class: 'ferntray-arrow',
            child: this._arrowIcon,
            reactive: true,
            can_focus: true,
            track_hover: true,
            accessible_name: 'Show hidden icons',
        });
        this._arrow.connect('clicked', () => this.togglePopup());

        this._box.connect('scroll-event', (_actor, event) => this._scrollPanel(event));
        this._box.add_child(this._icons);
        this._box.add_child(this._slot);

        // Dropping on the arrow sends an icon to the overflow box.
        this._arrow._delegate = {
            handleDragOver: source => {
                if (!(source instanceof TrayItem))
                    return DND.DragMotionResult.CONTINUE;
                this._autoScroll(null);
                this._clearDropMark();
                this.openPopup();
                return DND.DragMotionResult.MOVE_DROP;
            },
            acceptDrop: source => {
                if (!(source instanceof TrayItem))
                    return false;
                this._move(source, OVERFLOW, null);
                return true;
            },
        };
        this._box._delegate = this._dropTarget(PANEL, this._box);

        const right = Main.panel._rightBox;
        const quick = Main.panel.statusArea.quickSettings?.container;
        const hasQuick = quick && quick.get_parent() === right;

        if (ARROW_IN_CORNER) {
            if (hasQuick)
                right.insert_child_below(this._box, quick);
            else
                right.add_child(this._box);
            right.add_child(this._arrow);
        } else {
            this._box.add_child(this._arrow);
            if (hasQuick)
                right.insert_child_below(this._box, quick);
            else
                right.add_child(this._box);
        }
        this._updateArrow();
        // Stay out of the panel until FernTray actually owns the tray service.
        this._box.hide();
    }

    _buildPopup() {
        // Invisible layer under the box: a click outside the tray closes it.
        // No modal grab is used, so icons can be dragged to and from the panel.
        this._backdrop = new St.Widget({reactive: true, visible: false});
        this._backdrop.connect('button-press-event', () => {
            this.closePopup();
            return Clutter.EVENT_STOP;
        });
        this._backdrop.connect('touch-event', () => {
            this.closePopup();
            return Clutter.EVENT_STOP;
        });

        this._popup = new St.Bin({
            style_class: 'ferntray-popup',
            style: BOX_STYLE,
            reactive: true,
            visible: false,
        });
        const content = new St.BoxLayout({x_align: Clutter.ActorAlign.CENTER});
        this._gridLayout = new Clutter.GridLayout({column_spacing: 2, row_spacing: 2});
        this._grid = new St.Widget({layout_manager: this._gridLayout});
        this._emptyLabel = new St.Label({
            style_class: 'ferntray-empty',
            text: 'Drag icons here',
        });
        content.add_child(this._grid);
        content.add_child(this._emptyLabel);
        this._scroll = new St.ScrollView({
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.NEVER,
            overlay_scrollbars: true,
        });
        this._scroll.set_child(content);
        this._popup.set_child(this._scroll);
        this._popup._delegate = this._dropTarget(OVERFLOW, this._popup);

        this._tooltip = new St.Label({style_class: 'ferntray-tooltip', visible: false});

        Main.layoutManager.addTopChrome(this._backdrop);
        Main.layoutManager.addTopChrome(this._popup);
        // Not chrome: the tooltip never takes input.
        Main.uiGroup.add_child(this._tooltip);
    }

    togglePopup() {
        if (this._open)
            this.closePopup();
        else
            this.openPopup();
    }

    openPopup() {
        if (this._open)
            return;
        this._open = true;

        Main.panel.menuManager.activeMenu?.close(false);

        const [, arrowY] = this._arrow.get_transformed_position();
        const atTop = arrowY < Main.layoutManager.primaryMonitor.y +
            Main.layoutManager.primaryMonitor.height / 2;
        const edge = atTop ? arrowY + this._arrow.height : arrowY;

        this._backdrop.set_position(0, atTop ? edge : 0);
        this._backdrop.set_size(global.stage.width,
            atTop ? global.stage.height - edge : edge);
        this._backdrop.show();
        this._popup.remove_all_transitions();
        this._popup.show();
        this._fitPopup();
        this._positionPopup();
        this._updateArrow();
        this._animateOpen(atTop);
    }

    // The box grows out of the arrow and its icons pop in one after another.
    _animateOpen(atTop) {
        const [arrowX] = this._arrow.get_transformed_position();
        const [, , width] = this._popup.get_preferred_size();
        const pivotX = (arrowX + this._arrow.width / 2 - this._popup.x) / width;
        this._popup.set_pivot_point(Math.max(0, Math.min(1, pivotX)), atTop ? 0 : 1);
        this._popup.opacity = 0;
        this._popup.set_scale(0.85, 0.85);
        this._popup.translation_y = atTop ? -10 : 10;
        // Opacity gets its own curve: overshooting past 255 would flicker.
        this._popup.ease({
            opacity: 255,
            duration: FAST,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
        });
        this._popup.ease({
            scale_x: 1,
            scale_y: 1,
            translation_y: 0,
            duration: NORMAL,
            mode: Clutter.AnimationMode.EASE_OUT_BACK,
        });
        // Not while dragging: drop positions must stay stable.
        if (!this._dragItem) {
            this._itemsIn(OVERFLOW).forEach(
                (item, i) => popIn(item, 40 + Math.min(i, 15) * 18));
        }
    }

    closePopup(animate = true) {
        if (!this._open)
            return;
        this._open = false;
        for (const item of this._items.values()) {
            if (item.get_parent() === this._grid)
                item.closeMenu();
        }
        this._backdrop.hide();
        this._hideTooltip();
        this._updateArrow();

        this._popup.remove_all_transitions();
        if (!animate) {
            this._popup.hide();
            return;
        }
        this._popup.ease({
            opacity: 0,
            scale_x: 0.9,
            scale_y: 0.9,
            translation_y: this._popup.pivot_point.y ? 8 : -8,
            duration: FAST,
            mode: Clutter.AnimationMode.EASE_IN_QUAD,
            onComplete: () => this._popup.hide(),
        });
    }

    // Centred on the arrow, kept inside the screen.
    _positionPopup() {
        const monitor = Main.layoutManager.primaryMonitor;
        const [arrowX, arrowY] = this._arrow.get_transformed_position();
        const [, , width, height] = this._popup.get_preferred_size();
        const atTop = arrowY < monitor.y + monitor.height / 2;
        const margin = 6;

        const x = Math.max(monitor.x + margin, Math.min(
            arrowX + this._arrow.width / 2 - width / 2,
            monitor.x + monitor.width - width - margin));
        const y = atTop ? arrowY + this._arrow.height + margin : arrowY - height - margin;
        this._popup.set_position(Math.round(x), Math.round(y));
    }

    _updateArrow() {
        const [, y] = this._arrow.get_transformed_position();
        const atTop = !(y > global.stage.height / 2);
        const open = this._open;
        this._arrowIcon.ease({
            rotation_angle_z: atTop !== open ? 0 : 180,
            duration: NORMAL,
            mode: Clutter.AnimationMode.EASE_OUT_BACK,
        });
    }

    showTooltip(item, show) {
        if (!this._tooltip)
            return;
        if (!show || this._dragItem || !item.title) {
            this._hideTooltip();
            return;
        }
        this._tooltip.remove_all_transitions();
        this._tooltip.text = item.title.slice(0, 120);
        Main.uiGroup.set_child_above_sibling(this._tooltip, null);
        this._tooltip.opacity = 0;
        this._tooltip.show();
        this._tooltip.ease({opacity: 255, delay: 300, duration: FAST});

        const monitor = Main.layoutManager.primaryMonitor;
        const [x, y] = item.get_transformed_position();
        const [, , width, height] = this._tooltip.get_preferred_size();
        const atTop = y < monitor.y + monitor.height / 2;
        this._tooltip.set_position(
            Math.round(Math.max(monitor.x, Math.min(x + item.width / 2 - width / 2,
                monitor.x + monitor.width - width))),
            Math.round(atTop ? y + item.height + 4 : y - height - 4));
    }

    _hideTooltip() {
        this._tooltip.remove_all_transitions();
        this._tooltip.hide();
    }

    _onStageEvent(event) {
        if (!this._open || this._dragItem)
            return Clutter.EVENT_PROPAGATE;

        const type = event.type();
        if (type !== Clutter.EventType.BUTTON_PRESS && type !== Clutter.EventType.TOUCH_BEGIN)
            return Clutter.EVENT_PROPAGATE;

        // A press elsewhere on the panel closes the box but still does its job.
        const target = global.stage.get_event_actor(event);
        const inside = [this._popup, this._box, this._arrow, this._backdrop]
            .some(actor => actor === target || actor.contains(target));
        const inItemMenu = [...this._items.values()]
            .some(item => item._menu?.isOpen);
        if (!inside && !inItemMenu)
            this.closePopup();
        return Clutter.EVENT_PROPAGATE;
    }

    // ---- Items ------------------------------------------------------------

    _addItem(id, busName, path) {
        const item = new TrayItem(this, id, busName, path);
        item.connect('ready', () => {
            this._store.ensure(item.key);
            this._relayout();
        });
        item.connect('visibility-changed', () => this._relayout());
        this._items.set(id, item);
    }

    _removeItem(id) {
        const item = this._items.get(id);
        if (!item)
            return;
        this._items.delete(id);
        item.destroy();
        this._relayout();
    }

    // Items of one zone in saved order. Two items may share a key.
    _itemsIn(zone) {
        const ready = [...this._items.values()].filter(i => i.key !== null && !i.passive);
        return this._store.keys(zone).flatMap(key => ready.filter(i => i.key === key));
    }

    // Where each icon is on screen right now, and in which container.
    _snapshot() {
        return new Map([...this._items.values()]
            .filter(item => item.get_parent() && item.mapped)
            .map(item => [item, [item.get_parent(), ...item.get_transformed_position()]]));
    }

    // After the next layout pass, slide icons from their old places. Icons that
    // are new or changed container pop in instead.
    _animateFrom(before) {
        // Keep the oldest snapshot if several changes happen before a redraw.
        if (this._paintId)
            return;
        this._paintId = global.stage.connect('before-paint', () => {
            global.stage.disconnect(this._paintId);
            this._paintId = 0;
            for (const item of this._items.values()) {
                if (!item.mapped)
                    continue;
                item.remove_all_transitions();
                item.set_translation(0, 0, 0);
                item.set_scale(1, 1);
                const old = before.get(item);
                if (!old || old[0] !== item.get_parent()) {
                    popIn(item);
                    continue;
                }
                const [x, y] = item.get_transformed_position();
                if (Math.abs(old[1] - x) > 1 || Math.abs(old[2] - y) > 1)
                    slideFrom(item, old[1] - x, old[2] - y);
            }
        });
        global.stage.queue_redraw();
    }

    _relayout() {
        const before = this._snapshot();
        for (const item of this._items.values()) {
            item.get_parent()?.remove_child(item);
            item.visible = true;
        }

        this._itemsIn(PANEL).forEach(item => this._icons.add_child(item));

        const hidden = this._itemsIn(OVERFLOW);
        hidden.forEach((item, i) => this._gridLayout.attach(
            item, i % COLUMNS, Math.floor(i / COLUMNS), 1, 1));
        this._grid.visible = hidden.length > 0;
        this._emptyLabel.visible = hidden.length === 0;

        this._showPanelWindow();
        this._fitPopup();
        if (this._open)
            this._positionPopup();
        this._animateFrom(before);
    }

    // ---- Scrolling --------------------------------------------------------

    // Limits the overflow box to MAX_ROWS rows; the rest is reached by scrolling.
    _fitPopup() {
        const hidden = this._itemsIn(OVERFLOW);
        const scrollable = Math.ceil(hidden.length / COLUMNS) > MAX_ROWS;
        let height = -1;
        if (scrollable) {
            const [, cell] = hidden[0].get_preferred_height(-1);
            height = cell * MAX_ROWS + this._gridLayout.row_spacing * (MAX_ROWS - 1);
        }
        this._scroll.set_height(height);
        this._scroll.vscrollbar_policy =
            scrollable ? St.PolicyType.AUTOMATIC : St.PolicyType.NEVER;
        this._overflowScrolls = scrollable;
    }

    // Shows only MAX_PANEL_ICONS panel icons, so the tray never grows further.
    _showPanelWindow() {
        const icons = this._itemsIn(PANEL);
        const hidden = Math.max(0, icons.length - MAX_PANEL_ICONS);
        this._offset = Math.max(0, Math.min(this._offset, hidden));
        const first = hidden - this._offset;
        icons.forEach((item, i) => {
            item.visible = i >= first && i < first + MAX_PANEL_ICONS;
        });
    }

    _scrollWindow() {
        const before = this._snapshot();
        this._showPanelWindow();
        this._animateFrom(before);
    }

    // True when the wheel over this item should scroll the tray, not the app.
    isScrollable(item) {
        if (item.get_parent() === this._grid)
            return this._overflowScrolls;
        return this._itemsIn(PANEL).length > MAX_PANEL_ICONS;
    }

    _scrollPanel(event) {
        if (this._itemsIn(PANEL).length <= MAX_PANEL_ICONS)
            return Clutter.EVENT_PROPAGATE;

        const direction = event.get_scroll_direction();
        if (direction === Clutter.ScrollDirection.UP ||
            direction === Clutter.ScrollDirection.LEFT)
            this._offset++;
        else if (direction === Clutter.ScrollDirection.DOWN ||
            direction === Clutter.ScrollDirection.RIGHT)
            this._offset--;
        this._scrollWindow();
        return Clutter.EVENT_STOP;
    }

    // While dragging, holding the icon at an edge keeps scrolling.
    _autoScroll(key, interval, step) {
        if (key === this._autoKey)
            return;
        if (this._autoId)
            GLib.source_remove(this._autoId);
        this._autoId = 0;
        this._autoKey = key;
        if (!key)
            return;
        this._autoId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, interval, () => {
            step();
            return GLib.SOURCE_CONTINUE;
        });
    }

    _autoScrollAt(zone, actor, x, y) {
        const EDGE = 18;
        if (zone === OVERFLOW) {
            const direction = y < EDGE ? -1 : y > actor.height - EDGE ? 1 : 0;
            this._autoScroll(this._overflowScrolls && direction ? `box${direction}` : null,
                30, () => (this._scroll.vadjustment.value += direction * 6));
            return;
        }
        // On the panel the edges are the first visible icon and the drop slot.
        const [originX] = actor.get_transformed_position();
        const first = this._itemsIn(PANEL).find(i => i.visible);
        let direction = 0;
        if (first && originX + x < first.get_transformed_position()[0] + first.width / 2)
            direction = 1;
        else if (originX + x >= this._slot.get_transformed_position()[0])
            direction = -1;
        const scrolls = this._itemsIn(PANEL).length > MAX_PANEL_ICONS;
        this._autoScroll(scrolls && direction ? `panel${direction}` : null, 350, () => {
            this._offset += direction;
            this._scrollWindow();
        });
    }

    // ---- Drag and drop ----------------------------------------------------

    dragBegan(item) {
        this._dragItem = item;
        this._hideTooltip();
        item.closeMenu();
        this._slot.opacity = 0;
        this._slot.show();
        this._slot.ease({opacity: 255, duration: NORMAL});
    }

    dragEnded() {
        this._dragItem = null;
        this._autoScroll(null);
        this._clearDropMark();
        this._slot?.hide();
        if (this._open)
            this._positionPopup();
    }

    _dropTarget(zone, actor) {
        return {
            handleDragOver: (source, _dragActor, x, y) => {
                if (!(source instanceof TrayItem))
                    return DND.DragMotionResult.CONTINUE;
                this._autoScrollAt(zone, actor, x, y);
                this._markDrop(zone, this._itemAt(zone, actor, x, y, source));
                return DND.DragMotionResult.MOVE_DROP;
            },
            acceptDrop: (source, _dragActor, x, y) => {
                if (!(source instanceof TrayItem))
                    return false;
                const before = this._itemAt(zone, actor, x, y, source);
                this._move(source, zone, before?.key ?? null);
                return true;
            },
        };
    }

    // The item the dragged icon would be inserted in front of, or null for the end.
    _itemAt(zone, actor, x, y, source) {
        const [originX, originY] = actor.get_transformed_position();
        const px = originX + x;
        const py = originY + y;

        const items = this._itemsIn(zone).filter(i => i !== source);
        const shown = items.filter(i => i.visible);
        const found = shown.find(item => {
            const [ix, iy] = item.get_transformed_position();
            const beforeCentre = px < ix + item.width / 2;
            if (zone === PANEL)
                return beforeCentre;
            return py < iy || (py < iy + item.height && beforeCentre);
        });
        // Past the last shown panel icon means "before the first one scrolled away".
        return found ?? items[items.indexOf(shown.at(-1)) + 1 || items.length] ?? null;
    }

    _markDrop(zone, before) {
        this._clearDropMark();
        const marked = before?.visible ? before : zone === PANEL ? this._slot : null;
        marked?.add_style_class_name('ferntray-drop-before');
        this._marked = marked;
    }

    _clearDropMark() {
        this._marked?.remove_style_class_name('ferntray-drop-before');
        this._marked = null;
    }

    _move(item, zone, beforeKey) {
        this._clearDropMark();
        this._store.move(item.key, zone, beforeKey);
        // Re-parent after DND has finished with the source actor.
        if (this._moveId)
            return;
        this._moveId = GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
            this._moveId = 0;
            this._relayout();
            return GLib.SOURCE_REMOVE;
        });
    }

    destroy() {
        this._watcher.destroy();
        this._autoScroll(null);
        if (this._moveId)
            GLib.source_remove(this._moveId);
        global.stage.disconnect(this._stageId);
        Main.overview.disconnect(this._overviewId);
        Main.layoutManager.disconnect(this._monitorsId);
        this.closePopup(false);
        if (this._paintId)
            global.stage.disconnect(this._paintId);
        this._paintId = 0;

        for (const item of this._items.values())
            item.destroy();
        this._items.clear();

        for (const actor of [this._backdrop, this._popup]) {
            Main.layoutManager.removeChrome(actor);
            actor.destroy();
        }
        this._tooltip.destroy();
        this._backdrop = this._popup = this._tooltip = null;

        if (ARROW_IN_CORNER)
            this._arrow.destroy();
        this._box.destroy();
        this._slot = null;
    }
}

export default class FernTrayExtension extends Extension {
    enable() {
        this._tray = new Tray(this.path);
    }

    disable() {
        this._tray?.destroy();
        this._tray = null;
    }
}
