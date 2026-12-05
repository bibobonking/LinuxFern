// Remembers which icons are on the panel or in the overflow box, and their order.
import GLib from 'gi://GLib';

const DIR = GLib.build_filenamev([GLib.get_user_config_dir(), 'ferntray']);
const FILE = GLib.build_filenamev([DIR, 'layout.json']);

export const PANEL = 'panel';
export const OVERFLOW = 'overflow';

export class LayoutStore {
    constructor(newIconZone = PANEL) {
        this._newIconZone = newIconZone;
        this._zones = {[PANEL]: [], [OVERFLOW]: []};
        try {
            const [, bytes] = GLib.file_get_contents(FILE);
            const data = JSON.parse(new TextDecoder().decode(bytes));
            for (const zone of [PANEL, OVERFLOW]) {
                if (Array.isArray(data[zone]))
                    this._zones[zone] = data[zone].filter(k => typeof k === 'string');
            }
        } catch {
            // First run or damaged file: start with an empty layout.
        }
    }

    keys(zone) {
        return this._zones[zone];
    }

    ensure(key) {
        if (this._zones[PANEL].includes(key) || this._zones[OVERFLOW].includes(key))
            return;
        this._zones[this._newIconZone].push(key);
        this._save();
    }

    // Moves key into zone, before beforeKey (or to the end when null).
    move(key, zone, beforeKey = null) {
        if (key === beforeKey)
            return;
        for (const list of Object.values(this._zones)) {
            const index = list.indexOf(key);
            if (index >= 0)
                list.splice(index, 1);
        }
        const target = this._zones[zone];
        const index = beforeKey === null ? -1 : target.indexOf(beforeKey);
        target.splice(index < 0 ? target.length : index, 0, key);
        this._save();
    }

    _save() {
        try {
            GLib.mkdir_with_parents(DIR, 0o700);
            GLib.file_set_contents(FILE, JSON.stringify(this._zones, null, 2));
        } catch (e) {
            logError(e, 'FernTray: cannot save layout');
        }
    }
}
