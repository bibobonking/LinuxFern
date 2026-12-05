import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import St from 'gi://St';

import {Extension, InjectionManager} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Dash, DashIcon} from 'resource:///org/gnome/shell/ui/dash.js';

// Tweak these values
const BAR_HEIGHT = 16;          // black bar height (px, before UI scaling)
const ANIMATION_MS = 220;       // dock slide duration
const DOCK_MAX_HEIGHT = 0.15;   // dock uses at most 15% of the screen height
const PREVIEW_WIDTH = 220;      // window preview size in the window switcher
const PREVIEW_HEIGHT = 140;
const PREVIEW_MIN_WIDTH = 170;  // below this the picker scrolls instead of shrinking
const WHEEL_STEP = 60;          // px scrolled per mouse wheel step
const DRAG_THRESHOLD = 10;      // px moved before a press counts as a swipe

export default class FernDockExtension extends Extension {
    enable() {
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
        this._barHeight = BAR_HEIGHT * scale;
        this._bar = new St.Button({
            style_class: 'ferndock-bar',
            reactive: true,
            can_focus: true,
            visible: false,
            accessible_name: 'FernDock',
            child: new St.Widget({
                style_class: 'ferndock-pill',
                x_align: Clutter.ActorAlign.CENTER,
                y_align: Clutter.ActorAlign.CENTER,
                x_expand: true,
                y_expand: true,
            }),
        });
        this._bar.connect('clicked', () => this._togglePeek());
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

        Main.overview.dash.show();
    }

    // The dock reuses GNOME's Dash (pinning, drag and drop, menus, running dots)
    _createDash() {
        this._dash = new Dash();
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
        this._dash.showAppsButton.connect('clicked', button => {
            button.checked = false;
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

    _relayout() {
        this._closeSwitcher();
        const monitor = Main.layoutManager.primaryMonitor;
        if (!monitor)
            return;

        this._bar.set_position(monitor.x, monitor.y + monitor.height - this._barHeight);
        this._bar.set_size(monitor.width, this._barHeight);
        this._spacer.set_position(monitor.x, monitor.y + monitor.height - this._barHeight);
        this._spacer.set_size(monitor.width, this._barHeight);
        this._shield.set_position(0, 0);
        this._shield.set_size(global.stage.width, global.stage.height);
        this._dash.setMaxSize(monitor.width, Math.round(monitor.height * DOCK_MAX_HEIGHT));
        this._queueUpdate();
    }

    _dockSize() {
        const [, , width, height] = this._dash.get_preferred_size();
        return [Math.round(width), Math.round(height)];
    }

    // Is any window maximized, or dragged over the dock area?
    _isCovered(monitor) {
        const [width, height] = this._dockSize();
        const left = monitor.x + (monitor.width - width) / 2;
        const right = left + width;
        const top = monitor.y + monitor.height - height;
        const bottom = monitor.y + monitor.height;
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
            return r.x < right && r.x + r.width > left &&
                   r.y < bottom && r.y + r.height > top;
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
        if (this._bar.visible !== barVisible)
            this._bar.visible = barVisible;
        const shieldVisible = this._peek || this._switcher !== null;
        if (this._shield.visible !== shieldVisible)
            this._shield.visible = shieldVisible;

        const [width, height] = this._dockSize();
        const x = monitor.x + Math.floor((monitor.width - width) / 2);
        const y = monitor.y + monitor.height - height -
            (barVisible ? this._barHeight : 0);
        if (this._dash.x !== x || this._dash.y !== y)
            this._dash.set_position(x, y);

        this._setDockShown(dockShown, height);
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

    _setDockShown(shown, height) {
        if (this._dockShown === shown)
            return;
        this._dockShown = shown;

        const dash = this._dash;
        dash.remove_all_transitions();

        if (shown) {
            if (!dash.visible) {
                dash.translation_y = height;
                dash.opacity = 0;
                dash.show();
            }
            dash.ease({
                translation_y: 0,
                opacity: 255,
                duration: ANIMATION_MS,
                mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
            });
        } else {
            dash.ease({
                translation_y: height,
                opacity: 0,
                duration: ANIMATION_MS,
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
        const monitor = Main.layoutManager.primaryMonitor;
        const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        // Shrink the previews a little to fit, then scroll when there are too many
        const fitWidth = Math.floor((monitor.width - 40 * scale) / windows.length) - 24 * scale;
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
        scroll.width = Math.min(rowWidth, monitor.width - 40 * scale);
        const [, , width, height] = this._switcher.get_preferred_size();
        const [iconX] = icon.get_transformed_position();
        const [iconWidth] = icon.get_transformed_size();
        const x = Math.max(monitor.x, Math.min(
            iconX + iconWidth / 2 - width / 2,
            monitor.x + monitor.width - width));
        const y = this._dash.y - height - 8 * scale;
        this._switcher.set_position(Math.round(x), Math.round(y));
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
