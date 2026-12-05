import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import {Extension, InjectionManager} from 'resource:///org/gnome/shell/extensions/extension.js';
import {ShowAppsIcon} from 'resource:///org/gnome/shell/ui/dash.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const SHOW_APPS_ICON = 'view-app-grid-symbolic';

export default class FernIconDashExtension extends Extension {
    enable() {
        this._icon = Gio.icon_new_for_string(
            GLib.build_filenamev([this.path, 'icons', 'Fern.svg']));

        this._injections = new InjectionManager();
        const icon = this._icon;
        this._injections.overrideMethod(ShowAppsIcon.prototype, '_createIcon',
            original => function (size) {
                const actor = original.call(this, size);
                actor.icon_name = null;
                actor.gicon = icon;
                return actor;
            });

        // A dash that already exists keeps the icon it built at startup.
        this._brandDash();
    }

    disable() {
        this._injections?.clear();
        this._injections = null;

        const actor = this._showAppsActor();
        if (actor) {
            actor.gicon = null;
            actor.icon_name = SHOW_APPS_ICON;
        }
        this._icon = null;
    }

    _showAppsActor() {
        return Main.overview.dash?._showAppsIcon?._iconActor ?? null;
    }

    _brandDash() {
        const actor = this._showAppsActor();
        if (!actor)
            return;
        actor.icon_name = null;
        actor.gicon = this._icon;
    }
}
