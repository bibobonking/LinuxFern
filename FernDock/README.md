# FernDock

A GNOME Shell dock that gets out of the way.

FernDock reuses GNOME's own Dash — the same icons, favourites, and running
indicators — but places it on a fixed black bar at the bottom of the screen.
When you are not using it, the dock collapses into a small pill. Move toward it,
scroll, or swipe and it expands again.

## Behaviour

- **Collapsed by default.** A pill sits on the bottom bar. Hover, click, or
  scroll to expand.
- **Uses the real Dash.** Favourites, running apps, and drag-to-reorder come from
  GNOME, so behaviour stays consistent with the overview.
- **Window picker.** Clicking a running app shows its windows instead of only
  focusing the last one.
- **Peek mode.** Move the pointer to the bottom edge to preview the dock without
  committing to a full expand.
- **Scroll to cycle.** Scroll over the dock to move through windows or
  workspaces, depending on the action configured in the source.
- **Primary monitor only.** The bar is intentionally not mirrored on every
  display.

## Install

```sh
cp -r ferndock@bibobon ~/.local/share/gnome-shell/extensions/
gnome-extensions enable ferndock@bibobon
```

Log out and back in on X11, or restart GNOME Shell. On Wayland, log out first.
GNOME Shell 45–51 are declared in `metadata.json`.

## Test without logging out

```sh
bash ferndock@bibobon/dev.sh
```

The script copies the extension into your user extensions folder and opens a
nested GNOME Shell (`--devkit` on GNOME 49+, `--nested` on older versions). Your
real session is untouched. Enable the extension inside the nested window if it
is not already enabled.

## Files

| File | Purpose |
| --- | --- |
| `extension.js` | Dock construction, collapse/expand state, dash reuse, window picker |
| `stylesheet.css` | Bar, pill, and dash styling |
| `metadata.json` | UUID, name, supported Shell versions |
| `dev.sh` | Nested-shell test helper |

## Notes

FernDock depends on GNOME Shell internals (`Dash`, `AppFavorites`, `Main.layoutManager`).
Those APIs are not stable across major releases. If the dock does not appear
after a GNOME upgrade, check the extension's `metadata.json` shell-version list
first, then the journal:

```sh
journalctl --user -f -o cat /usr/bin/gnome-shell
```

## Licence

MIT. See [../LICENSE](../LICENSE).
