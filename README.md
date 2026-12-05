# LinuxFern

LinuxFern is a small collection of GNOME extensions and a native terminal that
make a stock GNOME desktop feel more deliberate: less wasted space, fewer
surprises, and a consistent fern-green identity.

It is not a distro and not a shell replacement. It is a UX layer you can adopt
piece by piece on top of GNOME Shell 45–51: a dock that collapses when idle, a
tray that behaves like Windows, a Show Apps icon that belongs to the desktop,
and a terminal that matches them.

## What is in here

| Project | Kind | What it changes |
| --- | --- | --- |
| [TerminalF](TerminalF/README.md) | Rust app | A compact terminal with tabs, split panes, themes, and a command palette |
| [FernDock](FernDock/README.md) | GNOME extension | A dock that collapses into a pill on a fixed bottom bar |
| [FernTray](FernTray/README.md) | GNOME extension | StatusNotifier tray icons with a Windows-style overflow box |
| [FernIconDash](FernIconDash/README.md) | GNOME extension | Puts the Fern mark on the Show Apps button |

Each project stands alone. Install only the parts you want.

## Install

### Extensions

Copy or symlink an extension directory into your GNOME extensions folder, then
enable it:

```sh
EXT=~/.local/share/gnome-shell/extensions
mkdir -p "$EXT"

# Example: FernDock
cp -r FernDock/ferndock@bibobon "$EXT/"
gnome-extensions enable ferndock@bibobon
```

The UUIDs are:

- `ferndock@bibobon`
- `ferntray@bibobon`
- `fernicondash@bibobon`

FernTray has a helper at `FernTray/install.sh`. FernDock and FernIconDash ship a
`dev.sh` that copies the extension and opens a nested GNOME Shell, so you can
test without logging out.

### TerminalF

```sh
cd TerminalF
cargo build --release
./target/release/terminal-f
```

Or run `./install.sh` inside `TerminalF/` to install the binary, desktop entry,
and icon for the current user.

## Requirements

- GNOME Shell 45–51 for the extensions. FernTray targets 46+.
- Rust 1.75+ and the usual `eframe`/`glow` system libraries for TerminalF.
- No third-party GNOME extensions are required, and none are modified.

FernTray talks to StatusNotifier hosts over D-Bus, the same protocol used by
Ubuntu AppIndicators. If another tray extension is present, FernTray will warn
about the conflict rather than fight it for the same icons.

## Design notes

The point is restraint. The dock hides instead of shrinking the workspace. The
tray overflows instead of stretching the top bar. The terminal title rail is 34
pixels and the tabs are 26, so chrome stays out of the way of text. The shared
palette is deep green-black with fern-green accents; light and warm variants
exist for people who do not want a dark desktop.

## Status

These are personal projects, developed and tested on Linux (X11 and Wayland).
The extensions use private GNOME Shell APIs in places and are pinned to the
Shell versions listed in each `metadata.json`. Expect breakage on a new GNOME
release until the extension is updated.

## Licence

MIT. See [LICENSE](LICENSE).
