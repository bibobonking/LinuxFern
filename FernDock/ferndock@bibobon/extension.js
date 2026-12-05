import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import St from 'gi://St';

import {Extension, InjectionManager} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {DashIcon} from 'resource:///org/gnome/shell/ui/dash.js';

import {FernDash, PIVOTS} from './dock.js';

// Tweak these values
const PREVIEW_WIDTH = 220;      // window preview size in the window switcher
const PREVIEW_HEIGHT = 140;
const PREVIEW_MIN_WIDTH = 170;  // below this the picker scrolls instead of shrinking
const WHEEL_STEP = 60;          // px scrolled per mouse wheel step
const DRAG_THRESHOLD = 10;      // px moved before a press counts as a swipe

export default class FernDockExtension extends Extension {
    enable() {
        this._settings = this.getSettings();
        this._side = this._settings.get_string('position');
        this._duration = this._settings.get_int('animation-duration');
        // Any settings change rebuilds the dock
        this._settings.connectObject('changed', () => {
            this.disable();
            this.enable();
        }, this);

        this._peek = false;          // dock was opened by clicking the bar
        this._covered = false;       // a window is maximized or overlaps the dock
        this._dockShown = false;
        this._inOverview = Main.overview.visible;
        this._updateId = 0;
        this._closeId = 0;
        this._switcher = null;       // window picker popup
        this._switcherIcon = null;

        // Transparent layer that catches outside clicks (the shell does not
        // receive clicks made on app windows under Wayland)
        this._shield = new St.Widget({reactive: true, visible: false});
        this._shield.connect('button-press-event', () => Clutter.EVENT_STOP);
        this._shield.connect('button-release-event', () => {
            this._closePeek();
            return Clutter.EVENT_STOP;
        });
        this._shield.connect('touch-event', (_actor, event) => {
            if (event.type() === Clutter.EventType.TOUCH_END)
                this._closePeek();
            return Clutter.EVENT_STOP;
        });
        Main.layoutManager.addChrome(this._shield);

        // Invisible spacer that reserves the bar area (strut). It is separate from
        // the bar so the bar can hide in the overview without resizing windows.
        // Added before the dock so it never sits on top of it.
        this._spacer = new St.Widget();
        this._hasStrut = false;
        Main.layoutManager.addChrome(this._spacer);
        Main.layoutManager.untrackChrome(this._spacer);

        this._createDash();

        // Added after the dock so the dock slides down behind the bar
        const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        this._barSize = this._settings.get_int('bar-thickness') * scale;
        const vertical = this._side !== 'bottom';
        this._pill = new St.Widget({
            style_class: vertical ? 'ferndock-pill-vertical' : 'ferndock-pill',
            x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.CENTER,
            x_expand: true,
            y_expand: true,
        });
        this._pill.set_pivot_point(0.5, 0.5);
        this._bar = new St.Button({
            style_class: 'ferndock-bar',
            reactive: true,
            track_hover: true,
            can_focus: true,
            visible: false,
            button_mask: St.ButtonMask.ONE | St.ButtonMask.THREE,
            accessible_name: 'FernDock',
            child: this._pill,
        });
        // Left click toggles the dock, right click opens the settings
        this._bar.connect('clicked', (_button, mouseButton) => {
            if (mouseButton === Clutter.BUTTON_SECONDARY)
                this.openPreferences();
            else
                this._togglePeek();
        });
        this._bar.connect('notify::hover', () => {
            const stretch = this._bar.hover ? 1.4 : 1;
            this._pill.ease({
                [vertical ? 'scale_y' : 'scale_x']: stretch,
                duration: this._duration,
                mode: Clutter.AnimationMode.EASE_OUT_BACK,
            });
        });
        Main.layoutManager.addChrome(this._bar);

        this._connectSignals();

        // Clicking an app with several windows opens the window picker
        const extension = this;
        this._injections = new InjectionManager();
        this._injections.overrideMethod(DashIcon.prototype, 'activate', original =>
            function (button) {
                if (!extension._handleActivate(this, button))
                    original.call(this, button);
            });

        // Keep GNOME's own overview dash hidden, even if something shows it again
        const originalDash = Main.overview.dash;
        originalDash.connectObject('notify::visible', () => {
            if (originalDash.visible)
                originalDash.hide();
        }, this);
        originalDash.hide();

        this._relayout();
    }

    disable() {
        this._settings.disconnectObject(this);
        this._settings = null;
        this._injections.clear();
        this._injections = null;
        this._closeSwitcher();
        if (this._updateId)
            GLib.source_remove(this._updateId);
        if (this._closeId)
            GLib.source_remove(this._closeId);
        this._updateId = 0;
        this._closeId = 0;

        for (const actor of global.get_window_actors())
            actor.meta_window?.disconnectObject(this);

        global.display.disconnectObject(this);
        global.workspace_manager.disconnectObject(this);
        Main.overview.disconnectObject(this);
        Main.layoutManager.disconnectObject(this);
        Main.overview.dash.disconnectObject(this);

        for (const actor of [this._bar, this._dash, this._spacer, this._shield]) {
            Main.layoutManager.removeChrome(actor);
            actor.destroy();
        }
        this._bar = null;
        this._dash = null;
        this._shield = null;
        this._spacer = null;
        this._pill = null;

        Main.overview.dash.show();
    }

    // The dock reuses GNOME's Dash (pinning, drag and drop, menus, running dots)
    _createDash() {
        this._dash = new FernDash({
            side: this._side,
            maxIconSize: this._settings.get_int('icon-size'),
            hoverZoom: this._settings.get_boolean('hover-zoom'),
        });
        this._dash.hide();
        this._dockShown = false;
        Main.layoutManager.addChrome(this._dash);

        // Re-center when the dock size changes (apps added or removed)
        this._dash.connect('notify::allocation', () => this._queueUpdate());

        // Close a temporarily opened dock after an app is clicked
        this._dash.connect('captured-event', (_actor, event) => {
            const type = event.type();
            const released =
                (type === Clutter.EventType.BUTTON_RELEASE && event.get_button() === 1) ||
                type === Clutter.EventType.TOUCH_END;
            if (released && this._peek)
                this._closeSoon();
            return Clutter.EVENT_PROPAGATE;
        });

        // "Show Apps" button
        this._dash.showAppsButton.button_mask = St.ButtonMask.ONE | St.ButtonMask.THREE;
        this._dash.showAppsButton.connect('clicked', (button, mouseButton) => {
            button.checked = false;
            if (mouseButton === Clutter.BUTTON_SECONDARY) {
                this.openPreferences();
                return;
            }
            this._closeSwitcher();
            this._peek = false;
            if (Main.overview.visible) {
                const original = Main.overview.dash.showAppsButton;
                original.checked = !original.checked;
            } else {
                Main.overview.show(2); // 2 = app grid
            }
        });
    }

    // Icons can be missing when the dock is built while the shell is still
    // starting, so build a fresh one once startup has finished
    _rebuildDash() {
        this._closeSwitcher();
        Main.layoutManager.removeChrome(this._dash);
        this._dash.destroy();
        this._createDash();
        Main.layoutManager.uiGroup.set_child_below_sibling(this._dash, this._bar);
        this._relayout();
    }

    _connectSignals() {
        global.display.connectObject(
            'window-created', (_display, win) => {
                this._trackWindow(win);
                this._queueUpdate();
            },
            'notify::focus-window', () => {
                // Close the dock when focus moves to another app
                if (this._peek && global.display.focus_window &&
                    global.display.focus_window !== this._focusAtOpen)
                    this._peek = false;
                if (this._switcher && global.display.focus_window &&
                    global.display.focus_window !== this._focusAtSwitcher)
                    this._closeSwitcher();
                this._queueUpdate();
            },
            'restacked', () => this._queueUpdate(),
            'in-fullscreen-changed', () => this._queueUpdate(),
            this);

        global.workspace_manager.connectObject(
            'active-workspace-changed', () => {
                this._closeSwitcher();
                this._peek = false;
                this._queueUpdate();
            }, this);

        Main.overview.connectObject(
            'showing', () => {
                this._inOverview = true;
                this._closeSwitcher();
                this._peek = false;
                this._update();
            },
            'hiding', () => {
                this._inOverview = false;
                this._closeSwitcher();
                this._update();
            },
            'hidden', () => this._queueUpdate(),
            this);

        Main.layoutManager.connectObject(
            'monitors-changed', () => this._relayout(),
            'startup-complete', () => this._rebuildDash(),
            this);

        for (const actor of global.get_window_actors())
            this._trackWindow(actor.meta_window);
    }

    _trackWindow(win) {
        win?.connectObject(
            'size-changed', () => this._queueUpdate(),
            'position-changed', () => this._queueUpdate(),
            'notify::minimized', () => this._queueUpdate(),
            'workspace-changed', () => this._queueUpdate(),
            'unmanaged', () => {
                win.disconnectObject(this);
                this._closeSwitcher(); // its preview must not outlive the window
                this._queueUpdate();
            },
            this);
    }

    // Primary monitor area below the top panel
    _area() {
        const monitor = Main.layoutManager.primaryMonitor;
        const panel = Main.layoutManager.panelBox.height;
        return {x: monitor.x, y: monitor.y + panel,
            width: monitor.width, height: monitor.height - panel};
    }

    _relayout() {
        this._closeSwitcher();
        if (!Main.layoutManager.primaryMonitor)
            return;

        const area = this._area();
        const size = this._barSize;
        const bar = {
            bottom: [area.x, area.y + area.height - size, area.width, size],
            left: [area.x, area.y, size, area.height],
            right: [area.x + area.width - size, area.y, size, area.height],
        }[this._side];
        for (const actor of [this._bar, this._spacer]) {
            actor.set_position(bar[0], bar[1]);
            actor.set_size(bar[2], bar[3]);
        }
        this._shield.set_position(0, 0);
        this._shield.set_size(global.stage.width, global.stage.height);
        if (this._side === 'bottom')
            this._dash.setMaxSize(area.width, Math.round(area.height * 0.2));
        else
            this._dash.setMaxSize(Math.round(area.width * 0.2), area.height);
        this._queueUpdate();
    }

    // Where the dock sits when shown, `offset` px away from the screen edge
    _dockRect(offset) {
        const area = this._area();
        const [, , naturalWidth, naturalHeight] = this._dash.get_preferred_size();
        const width = Math.round(naturalWidth);
        const height = Math.round(naturalHeight);
        let x = area.x + Math.floor((area.width - width) / 2);
        let y = area.y + Math.floor((area.height - height) / 2);

        if (this._side === 'bottom')
            y = area.y + area.height - height - offset;
        else if (this._side === 'left')
            x = area.x + offset;
        else
            x = area.x + area.width - width - offset;
        return {x, y, width, height};
    }

    // Is any window maximized, or dragged over the dock area?
    _isCovered(monitor) {
        const dock = this._dockRect(0);
        const workspace = global.workspace_manager.get_active_workspace();
        const types = [
            Meta.WindowType.NORMAL,
            Meta.WindowType.DIALOG,
            Meta.WindowType.MODAL_DIALOG,
            Meta.WindowType.UTILITY,
        ];

        return global.get_window_actors().some(actor => {
            const win = actor.meta_window;
            if (!win || win.minimized || !types.includes(win.get_window_type()) ||
                !win.located_on_workspace(workspace) || !win.showing_on_its_workspace())
                return false;

            if (win.get_monitor() === Main.layoutManager.primaryIndex &&
                win.maximized_horizontally && win.maximized_vertically)
                return true;

            const r = win.get_frame_rect();
            return r.x < dock.x + dock.width && r.x + r.width > dock.x &&
                   r.y < dock.y + dock.height && r.y + r.height > dock.y;
        });
    }

    _queueUpdate() {
        if (this._updateId)
            return;
        this._updateId = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._updateId = 0;
            this._update();
            return GLib.SOURCE_REMOVE;
        });
    }

    _update() {
        const monitor = Main.layoutManager.primaryMonitor;
        if (!monitor || !this._dash)
            return;

        const fullscreen = monitor.inFullscreen && !this._inOverview;
        this._covered = this._isCovered(monitor);
        if (!this._covered || fullscreen)
            this._peek = false;
        if (fullscreen)
            this._closeSwitcher();

        // The strut stays while in the overview so windows are not resized,
        // but the bar itself is hidden there.
        const reserveBar = this._covered && !monitor.inFullscreen;
        const barVisible = reserveBar && !this._inOverview;
        const dockShown = !fullscreen &&
            (this._inOverview || !this._covered || this._peek);

        this._setStrut(reserveBar);
        if (this._bar.visible !== barVisible) {
            this._bar.visible = barVisible;
            if (barVisible)
                this._animatePill();
        }
        const shieldVisible = this._peek || this._switcher !== null;
        if (this._shield.visible !== shieldVisible)
            this._shield.visible = shieldVisible;

        const {x, y, width, height} = this._dockRect(barVisible ? this._barSize : 0);
        if (this._dash.x !== x || this._dash.y !== y)
            this._dash.set_position(x, y);

        this._setDockShown(dockShown, width, height);
    }

    _setStrut(enabled) {
        if (this._hasStrut === enabled)
            return;
        this._hasStrut = enabled;

        // Hidden chrome can still reserve space, so re-track to toggle it
        Main.layoutManager.untrackChrome(this._spacer);
        if (enabled)
            Main.layoutManager.trackChrome(this._spacer, {affectsStruts: true});
    }

    _animatePill() {
        this._pill.remove_all_transitions();
        this._pill.set_scale(0, 0);
        this._pill.ease({
            scale_x: 1,
            scale_y: 1,
            duration: this._duration * 1.5,
            mode: Clutter.AnimationMode.EASE_OUT_BACK,
        });
    }

    _setDockShown(shown, width, height) {
        if (this._dockShown === shown)
            return;
        this._dockShown = shown;

        const dash = this._dash;
        const style = this._settings.get_string('animation-style');
        const duration = style === 'none' ? 0 : this._duration;
        const hidden = {translation_x: 0, translation_y: 0, scale_x: 1, scale_y: 1, opacity: 0};
        if (style === 'zoom') {
            hidden.scale_x = hidden.scale_y = 0.7;
        } else if (style !== 'fade') {
            if (this._side === 'bottom')
                hidden.translation_y = height;
            else
                hidden.translation_x = this._side === 'left' ? -width : width;
        }

        dash.remove_all_transitions();
        dash.set_pivot_point(...PIVOTS[this._side]);

        if (shown) {
            if (!dash.visible) {
                dash.set(hidden);
                dash.show();
            }
            const bouncy = style === 'spring' || style === 'zoom';
            dash.ease({
                translation_x: 0,
                translation_y: 0,
                scale_x: 1,
                scale_y: 1,
                opacity: 255,
                duration,
                mode: bouncy ? Clutter.AnimationMode.EASE_OUT_BACK
                    : Clutter.AnimationMode.EASE_OUT_CUBIC,
            });
            if (bouncy)
                dash.popIcons(duration);
        } else {
            dash.ease({
                ...hidden,
                duration: duration * 0.8,
                mode: Clutter.AnimationMode.EASE_IN_CUBIC,
                onComplete: () => dash.hide(),
            });
        }
    }

    _togglePeek() {
        if (this._inOverview)
            return;
        this._closeSwitcher();
        this._peek = !this._peek;
        this._focusAtOpen = global.display.focus_window;
        this._update();
    }

    _closePeek() {
        this._closeSwitcher();
        this._peek = false;
        this._update();
    }

    _closeSoon() {
        if (this._closeId)
            return;
        this._closeId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 250, () => {
            this._closeId = 0;
            // Keep the dock open while a menu or the window picker is open
            if (!global.stage.get_grab_actor() && !this._switcher)
                this._closePeek();
            return GLib.SOURCE_REMOVE;
        });
    }

    // Returns true when the click was handled by the window picker
    _handleActivate(icon, button) {
        if (!this._dash.contains(icon))
            return false;

        const state = Clutter.get_current_event()?.get_state() ?? 0;
        const wantsNewWindow = button === Clutter.BUTTON_MIDDLE ||
            (state & Clutter.ModifierType.CONTROL_MASK) !== 0;
        const windows = icon.app.get_windows()
            .filter(win => !win.skip_taskbar)
            .sort((a, b) => a.get_stable_sequence() - b.get_stable_sequence());
        const wasOpen = this._switcherIcon === icon;
        this._closeSwitcher();

        if (wantsNewWindow || windows.length < 2) {
            this._queueUpdate();
            return false;
        }

        // A second click on the same icon just closes the picker
        if (wasOpen)
            this._update();
        else
            this._openSwitcher(icon, windows);
        return true;
    }

    _openSwitcher(icon, windows) {
        const area = this._area();
        const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        // Space next to the dock
        const room = area.width - (this._side === 'bottom' ? 0 : this._dash.width + this._barSize);
        // Shrink the previews a little to fit, then scroll when there are too many
        const fitWidth = Math.floor((room - 40 * scale) / windows.length) - 24 * scale;
        const maxWidth = Math.max(PREVIEW_MIN_WIDTH * scale,
            Math.min(PREVIEW_WIDTH * scale, fitWidth));
        const maxHeight = PREVIEW_HEIGHT * scale;

        this._switcher = new St.Bin({style_class: 'ferndock-switcher', reactive: true});
        this._switcherIcon = icon;
        this._focusAtSwitcher = global.display.focus_window;
        this._swiped = false;

        const row = new St.BoxLayout({style_class: 'ferndock-preview-row'});
        for (const win of windows)
            row.add_child(this._createPreview(win, maxWidth, maxHeight));

        const scroll = new St.ScrollView({
            style_class: 'hfade',
            hscrollbar_policy: St.PolicyType.EXTERNAL,
            vscrollbar_policy: St.PolicyType.NEVER,
            reactive: true,
        });
        if (scroll.add_actor)
            scroll.add_actor(row); // GNOME 45
        else
            scroll.set_child(row);
        this._switcher.set_child(scroll);
        this._enableScrolling(scroll, scale);

        Main.layoutManager.addChrome(this._switcher);

        const [, , rowWidth] = row.get_preferred_size();
        scroll.width = Math.min(rowWidth, room - 40 * scale);
        const [, , width, height] = this._switcher.get_preferred_size();
        const [iconX, iconY] = icon.get_transformed_position();
        const [iconWidth, iconHeight] = icon.get_transformed_size();
        const gap = 8 * scale;
        let x = iconX + iconWidth / 2 - width / 2;
        let y = this._dash.y - height - gap;
        if (this._side !== 'bottom') {
            x = this._side === 'left'
                ? this._dash.x + this._dash.width + gap
                : this._dash.x - width - gap;
            y = iconY + iconHeight / 2 - height / 2;
        }
        x = Math.max(area.x, Math.min(x, area.x + area.width - width));
        y = Math.max(area.y, Math.min(y, area.y + area.height - height));
        this._switcher.set_position(Math.round(x), Math.round(y));
        this._switcher.set_pivot_point(...PIVOTS[this._side]);
        this._switcher.set({scale_x: 0.85, scale_y: 0.85, opacity: 0});
        this._switcher.ease({
            scale_x: 1,
            scale_y: 1,
            opacity: 255,
            duration: this._duration,
            mode: Clutter.AnimationMode.EASE_OUT_BACK,
        });
        this._update();
    }

    // Mouse wheel, touchpad, touch swipe and mouse drag
    _enableScrolling(scroll, scale) {
        const adjustment = scroll.hadjustment ?? scroll.hscroll.adjustment;
        let startX = null;
        let startValue = 0;

        scroll.connect('captured-event', (_actor, event) => {
            const type = event.type();

            if (type === Clutter.EventType.SCROLL) {
                if (event.get_flags() & Clutter.EventFlags.FLAG_POINTER_EMULATED)
                    return Clutter.EVENT_STOP;

                const direction = event.get_scroll_direction();
                let steps = 0;
                if (direction === Clutter.ScrollDirection.SMOOTH) {
                    const [dx, dy] = event.get_scroll_delta();
                    steps = Math.abs(dx) > Math.abs(dy) ? dx : dy;
                } else if (direction === Clutter.ScrollDirection.UP ||
                           direction === Clutter.ScrollDirection.LEFT) {
                    steps = -1;
                } else {
                    steps = 1;
                }
                adjustment.value += steps * WHEEL_STEP * scale;
                return Clutter.EVENT_STOP;
            }

            if (type === Clutter.EventType.TOUCH_BEGIN ||
                (type === Clutter.EventType.BUTTON_PRESS && event.get_button() === 1)) {
                [startX] = event.get_coords();
                startValue = adjustment.value;
                this._swiped = false;
            } else if (type === Clutter.EventType.TOUCH_UPDATE ||
                       (type === Clutter.EventType.MOTION &&
                        event.get_state() & Clutter.ModifierType.BUTTON1_MASK)) {
                if (startX !== null) {
                    const [x] = event.get_coords();
                    if (Math.abs(x - startX) > DRAG_THRESHOLD * scale)
                        this._swiped = true;
                    if (this._swiped)
                        adjustment.value = startValue + startX - x;
                }
            } else if (type === Clutter.EventType.TOUCH_END ||
                       type === Clutter.EventType.TOUCH_CANCEL ||
                       type === Clutter.EventType.BUTTON_RELEASE) {
                startX = null;
            }
            return Clutter.EVENT_PROPAGATE;
        });
    }

    _createPreview(win, maxWidth, maxHeight) {
        const content = new St.BoxLayout();
        content.layout_manager.orientation = Clutter.Orientation.VERTICAL;

        const frame = new St.Bin({width: maxWidth, height: maxHeight});
        const actor = win.get_compositor_private();
        if (actor && actor.width > 0 && actor.height > 0) {
            const ratio = Math.min(maxWidth / actor.width, maxHeight / actor.height, 1);
            frame.set_child(new Clutter.Clone({
                source: actor,
                width: Math.round(actor.width * ratio),
                height: Math.round(actor.height * ratio),
                x_align: Clutter.ActorAlign.CENTER,
                y_align: Clutter.ActorAlign.CENTER,
            }));
        }
        content.add_child(frame);

        content.add_child(new St.Label({
            style_class: 'ferndock-preview-title',
            text: win.get_title() ?? '',
            width: maxWidth,
        }));

        const item = new St.Button({
            style_class: 'ferndock-preview',
            can_focus: true,
            child: content,
        });
        item.connect('clicked', () => {
            if (this._swiped)
                return; // the press was a swipe, not a click
            this._closeSwitcher();
            this._peek = false;
            Main.activateWindow(win);
            this._update();
        });
        return item;
    }

    _closeSwitcher() {
        if (!this._switcher)
            return;
        const switcher = this._switcher;
        this._switcher = null;
        this._switcherIcon = null;
        Main.layoutManager.removeChrome(switcher);
        switcher.destroy();
        this._queueUpdate();
    }
}
