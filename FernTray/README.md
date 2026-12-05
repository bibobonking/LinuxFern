# FernTray

A StatusNotifier tray for GNOME Shell with a Windows-style overflow box.

GNOME removed the legacy tray years ago, and most "tray" extensions either show
every icon in the top bar or hide them behind a menu. FernTray keeps a small
number of icons visible and puts the rest in a popover that opens like the
Windows 11 overflow panel.

## Behaviour

- **StatusNotifierItem / D-BusMenu.** Icons register over the standard
  `org.kde.StatusNotifierWatcher` protocol, the same one used by Ubuntu
  AppIndicators. Existing apps need no changes.
- **Overflow box.** Icons that do not fit move into a grid popover. The box
  remembers which icons were pinned and restores the layout on the next login.
- **Drag and drop.** Drag icons between the bar and the overflow box, or reorder
  them inside either area.
- **Animated transitions.** Opening and closing the overflow uses short,
  interruptible animations rather than a hard cut.
- **Saved layout.** `layoutStore.js` persists order and pinning per icon id.
- **D-Bus menus.** `dbusMenu.js` renders application menus with sections,
  separators, checkboxes, and radio items.
- **Conflict detection.** If another StatusNotifier host is already running,
  FernTray logs a warning instead of registering duplicate icons.

## Install

```sh
./install.sh
gnome-extensions enable ferntray@bibobon
```

Log out and back in. The installer copies `ferntray@bibobon/` into
`~/.local/share/gnome-shell/extensions/`.

GNOME Shell 46–51 are declared in `metadata.json`.

## Test without touching your session

```sh
./test-ferntray.sh          # keep the saved icon layout between runs
./test-ferntray.sh --clean  # forget layout and test settings first
```

This starts a nested GNOME Shell in a private D-Bus session. Eight fake tray
icons (`fake-icons.py`) register themselves so you can exercise overflow,
drag-and-drop, and menus. Your real session, settings, and extensions are not
modified. Logs land under `~/.cache/ferntray-test/`.

## Files

| File | Purpose |
| --- | --- |
| `extension.js` | Extension entry point, top-bar item, overflow button |
| `watcher.js` | StatusNotifierWatcher registration and item tracking |
| `trayItem.js` | One tray icon: pixmap, tooltip, click, menu |
| `dbusMenu.js` | D-BusMenu parsing and rendering |
| `layoutStore.js` | Persisted order and pinned state |
| `animations.js` | Overflow open/close animation helpers |
| `stylesheet.css` | Bar, popover, and item styling |
| `fake-icons.py` | Test-only StatusNotifier publishers |
| `install.sh` | Copy the extension into the user extensions folder |
| `test-ferntray.sh` | Nested-shell test harness |

## Notes

StatusNotifier is a D-Bus protocol, not a GNOME API, so the extension depends on
the host being the only one of its kind. Disable Ubuntu AppIndicators (or any
other tray host) if you see duplicate icons. The test harness disables
`ubuntu-appindicators@ubuntu.com` automatically inside the nested session.

## Licence

MIT. See [../LICENSE](../LICENSE).
