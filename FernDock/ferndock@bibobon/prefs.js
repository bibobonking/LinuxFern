import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import Gtk from 'gi://Gtk';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

export default class FernDockPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = this.getSettings();
        const page = new Adw.PreferencesPage();
        window.add(page);

        const addGroup = title => {
            const group = new Adw.PreferencesGroup({title});
            page.add(group);
            return group;
        };

        const addChoice = (group, key, title, choices) => {
            const values = Object.keys(choices);
            const row = new Adw.ComboRow({
                title,
                model: Gtk.StringList.new(Object.values(choices)),
                selected: values.indexOf(settings.get_string(key)),
            });
            row.connect('notify::selected', () =>
                settings.set_string(key, values[row.selected]));
            group.add(row);
        };

        const addNumber = (group, key, title, lower, upper, step) => {
            const row = new Adw.SpinRow({
                title,
                adjustment: new Gtk.Adjustment({lower, upper, step_increment: step}),
            });
            settings.bind(key, row, 'value', Gio.SettingsBindFlags.DEFAULT);
            group.add(row);
        };

        const dock = addGroup('Dock');
        addChoice(dock, 'position', 'Position',
            {bottom: 'Bottom', left: 'Left', right: 'Right'});
        addNumber(dock, 'icon-size', 'Maximum icon size', 24, 64, 8);
        addNumber(dock, 'bar-thickness', 'Black bar thickness', 10, 40, 2);

        const animation = addGroup('Animation');
        addChoice(animation, 'animation-style', 'Style',
            {spring: 'Spring', slide: 'Slide', zoom: 'Zoom', fade: 'Fade', none: 'None'});
        addNumber(animation, 'animation-duration', 'Duration (ms)', 100, 600, 20);
        const zoom = new Adw.SwitchRow({title: 'Zoom icons on hover'});
        settings.bind('hover-zoom', zoom, 'active', Gio.SettingsBindFlags.DEFAULT);
        animation.add(zoom);
    }
}
