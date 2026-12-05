# FernIconDash

Replaces the GNOME Show Apps grid icon with the Fern mark.

The default Show Apps button is a grid of dots. FernIconDash swaps it for the
Fern SVG shipped with LinuxFern, using the Shell's `InjectionManager` so the
change survives the overview being rebuilt.

## Behaviour

- **Show Apps icon only.** The Activities label and the app grid contents are
  untouched.
- **SVG asset.** The icon lives at `fernicondash@bibobon/icons/Fern.svg` and is
  loaded as a Gio icon, so it scales cleanly at any shell size.
- **Re-applies on rebuild.** The injection manager removes the old actor when the
  extension is disabled and installs the new one when it is enabled.

## Install

```sh
cp -r fernicondash@bibobon ~/.local/share/gnome-shell/extensions/
gnome-extensions enable fernicondash@bibobon
```

Log out and back in on X11, or restart GNOME Shell. On Wayland, log out first.
GNOME Shell 45–51 are declared in `metadata.json`.

## Test without logging out

```sh
bash fernicondash@bibobon/dev.sh
```

The script copies the extension into your user extensions folder and opens a
nested GNOME Shell. Open the overview inside that window to see the icon.

## Files

| File | Purpose |
| --- | --- |
| `extension.js` | Injection and cleanup of the Show Apps icon |
| `icons/Fern.svg` | The Fern mark |
| `metadata.json` | UUID, name, supported Shell versions |
| `dev.sh` | Nested-shell test helper |

## Notes

Changing Shell actors is version-sensitive. If the icon does not change after a
GNOME upgrade, check `metadata.json` and the journal:

```sh
journalctl --user -f -o cat /usr/bin/gnome-shell
```

## Licence

MIT. See [../LICENSE](../LICENSE).
