import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import * as AppFavorites from 'resource:///org/gnome/shell/ui/appFavorites.js';
import * as DND from 'resource:///org/gnome/shell/ui/dnd.js';
import {Dash} from 'resource:///org/gnome/shell/ui/dash.js';

const ICON_SIZES = [16, 22, 24, 32, 48, 64];
const HOVER_ZOOM = 1.18;

// Pivot on the screen edge, so icons and the dock grow away from it
export const PIVOTS = {bottom: [0.5, 1], left: [0, 0.5], right: [1, 0.5]};

// GNOME's Dash with a vertical mode, a size limit and a few animations
export const FernDash = GObject.registerClass(
class FernDash extends Dash {
    constructor({side, maxIconSize, hoverZoom}) {
        super();
        this._side = side;
        this._iconLimit = maxIconSize;
        this._hoverZoom = hoverZoom;
        this.vertical = side !== 'bottom';

        this.connect('destroy', () => (this._destroyed = true));

        // Do not crop zoomed icons
        this.offscreen_redirect = Clutter.OffscreenRedirect.AUTOMATIC_FOR_OPACITY;
        this._box.clip_to_allocation = false;

        if (this.vertical)
            this._makeVertical();
        this._decorate(this._showAppsIcon);
    }

    // GNOME 45/46 does not disconnect the Dash's global signals when it is
    // destroyed, so ignore those that arrive afterwards
    _queueRedisplay() {
        if (!this._destroyed)
            super._queueRedisplay();
    }

    _onItemDragBegin() {
        if (!this._destroyed)
            super._onItemDragBegin();
    }

    _endItemDrag() {
        if (!this._destroyed)
            super._endItemDrag();
    }

    _onWindowDragBegin() {
        if (!this._destroyed)
            super._onWindowDragBegin?.();
    }

    _onWindowDragEnd() {
        if (!this._destroyed)
            super._onWindowDragEnd?.();
    }

    _makeVertical() {
        this.add_style_class_name('ferndock-vertical');
        this._dashContainer.layout_manager.orientation = Clutter.Orientation.VERTICAL;
        this._box.layout_manager = new Clutter.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
        });

        const sizer = this._background.get_first_child();
        sizer.clear_constraints();
        sizer.add_constraint(new Clutter.BindConstraint({
            source: this._showAppsIcon.icon,
            coordinate: Clutter.BindCoordinate.WIDTH,
        }));
        sizer.add_constraint(new Clutter.BindConstraint({
            source: this._dashContainer,
            coordinate: Clutter.BindCoordinate.HEIGHT,
        }));
    }

    _createAppItem(app) {
        const item = super._createAppItem(app);
        const sides = {bottom: St.Side.BOTTOM, left: St.Side.LEFT, right: St.Side.RIGHT};
        item.child._popupMenuSide = sides[this._side];
        this._decorate(item);
        item.child.connect('clicked', () => this._bounce(item.child.icon));
        return item;
    }

    _decorate(item) {
        const button = item.child;
        button.set_pivot_point(...PIVOTS[this._side]);
        button.connect('notify::hover', () => {
            if (!this._hoverZoom)
                return;
            const zoom = button.hover ? HOVER_ZOOM : 1;
            button.ease({
                scale_x: zoom,
                scale_y: zoom,
                duration: 160,
                mode: Clutter.AnimationMode.EASE_OUT_BACK,
            });
        });

        // Tooltips go beside a vertical dock instead of above it
        if (this.vertical) {
            const side = this._side;
            item.showLabel = function () {
                if (!this._labelText || !this.label)
                    return;
                this.label.set_text(this._labelText);
                this.label.opacity = 0;
                this.label.show();
                const [x, y] = this.get_transformed_position();
                const [width, height] = this.get_transformed_size();
                const gap = 8;
                this.label.set_position(
                    Math.round(side === 'left' ? x + width + gap : x - this.label.width - gap),
                    Math.round(y + (height - this.label.height) / 2));
                this.label.ease({opacity: 255, duration: 150});
            };
        }
    }

    _bounce(icon) {
        const property = this.vertical ? 'translation_x' : 'translation_y';
        const direction = this._side === 'left' ? 1 : -1;
        icon.remove_all_transitions();
        icon.ease({
            [property]: 14 * direction,
            duration: 140,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            onComplete: () => icon.ease({
                [property]: 0,
                duration: 360,
                mode: Clutter.AnimationMode.EASE_OUT_BOUNCE,
            }),
        });
    }

    // Icons pop in one after another when the dock appears
    popIcons(duration) {
        [...this._box.get_children(), this._showAppsIcon]
            .filter(item => item.child)
            .forEach((item, index) => {
                item.child.remove_all_transitions();
                item.child.set_scale(0.5, 0.5);
                item.child.ease({
                    scale_x: 1,
                    scale_y: 1,
                    delay: index * 18,
                    duration,
                    mode: Clutter.AnimationMode.EASE_OUT_BACK,
                });
            });
    }

    _adjustIconSize() {
        if (this._maxWidth === -1 || this._maxHeight === -1)
            return;

        const items = [...this._box.get_children(), this._showAppsIcon]
            .filter(item => item.child?._delegate?.icon && !item.animatingOut);
        const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        const length = this.vertical ? this._maxHeight : this._maxWidth;
        const room = (length - 48 * scale) / items.length - 24 * scale;
        const fitting = ICON_SIZES.filter(
            size => size <= this._iconLimit && size * scale <= room);
        const iconSize = fitting.at(-1) ?? ICON_SIZES[0];

        if (iconSize !== this.iconSize) {
            this.iconSize = iconSize;
            this.emit('icon-size-changed');
        }
        for (const item of items)
            item.child._delegate.icon.setIconSize(iconSize);
    }

    _redisplay() {
        super._redisplay();
        if (!this._separator)
            return;
        if (this.vertical) {
            const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
            this._separator.x_align = Clutter.ActorAlign.CENTER;
            this._separator.set_size(this.iconSize * scale, scale);
        } else {
            this._separator.height = this.iconSize;
        }
    }

    handleDragOver(source, actor, x, y, time) {
        if (!this.vertical)
            return super.handleDragOver(source, actor, x, y, time);

        const app = Dash.getAppFromSource(source);
        if (!app || app.is_window_backed() || !global.settings.is_writable('favorite-apps'))
            return DND.DragMotionResult.NO_DROP;
        return DND.DragMotionResult.MOVE_DROP;
    }

    acceptDrop(source, actor, x, y, time) {
        if (!this.vertical)
            return super.acceptDrop(source, actor, x, y, time);

        const app = Dash.getAppFromSource(source);
        if (!app || app.is_window_backed() || !global.settings.is_writable('favorite-apps'))
            return false;

        const id = app.get_id();
        const favorites = AppFavorites.getAppFavorites();
        const map = favorites.getFavoriteMap();
        // Position = number of other favorites above the pointer
        const position = this._box.get_children().filter(item => {
            const other = item.child?._delegate?.app?.get_id();
            return other && other !== id && other in map &&
                item.y + item.height / 2 < y;
        }).length;

        GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            if (id in map)
                favorites.moveFavoriteToPos(id, position);
            else
                favorites.addFavoriteAtPos(id, position);
            return GLib.SOURCE_REMOVE;
        });
        return true;
    }
});
