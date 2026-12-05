# TerminalF

A compact, fast terminal for GNOME, built in Rust. TerminalF is the terminal
piece of [LinuxFern](../README.md): a native window with a title rail that
recedes, dense tabs, real split panes, and a fern-green palette that matches the
rest of the desktop.

No Electron, no web engine, no GPU-heavy compositor. It is an `egui` app running
on `glow`, with a real PTY underneath.

```
┌──────────────────────────────────────────────────────────────────────┐
│ 🌿  ● bash   ● vim   +                                   –  □  ×     │  34 px rail
├──────────────────────────────────────────────────────────────────────┤
│ ~/Projects/LinuxFern $ cargo run                                     │
│   Compiling terminal-f v0.1.0                                        │
│    Finished dev [unoptimized] target(s) in 6.4s                      │
├──────────────────────────────────────┬───────────────────────────────┤
│ ~/Projects/LinuxFern $ git status    │ ~ $ ls                        │
│ On branch main                       │ README.md  src  Cargo.toml     │
│                                      │                               │
└──────────────────────────────────────┴───────────────────────────────┘
```

The diagram is a layout sketch, not a screenshot. The actual window uses the
Fern theme (deep green-black background, fern-green accent) by default.

## What it does

- **Tabs** in a 34 px custom title rail: status dot, truncating title, close
  button, overflow chip when they no longer fit.
- **Split panes** horizontally or vertically, recursively, with draggable
  dividers and per-split ratios.
- **Real PTY** via `portable-pty`, so interactive programs, job control, resize
  signals, and `Ctrl+C` behave normally.
- **VT parser** via `vt100`: 256-colour and truecolor SGR, cursor shapes,
  alternate screen, scrollback, mouse reporting (default, UTF-8, SGR), bracketed
  paste.
- **Selection and clipboard**: drag to select, `Ctrl+Shift+C` copies,
  `Ctrl+Shift+V` pastes.
- **Command palette** (`Ctrl+Shift+P`) that runs every app action by name.
- **Settings** (`Ctrl+,`) for theme, font size, padding, scrollback, cursor
  style, blink, and shell path. Saved to JSON.
- **Four themes**: Fern (default), Paper, Midnight, Ember.

## Keyboard

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+T` | New tab |
| `Ctrl+Shift+W` | Close pane (closes tab if it is the last pane) |
| `Ctrl+Shift+D` | Split right |
| `Ctrl+Shift+E` | Split down |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+1` … `Ctrl+9` | Jump to tab |
| `Ctrl+Shift+←/→` | Cycle focus between panes |
| `Ctrl+Shift+P` | Command palette |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy / paste |
| `Ctrl+Shift+R` | Restart the focused pane |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Font bigger / smaller / reset |
| `Ctrl+,` | Settings |
| `F11` | Fullscreen |

Everything in the palette is also reachable with the mouse.

## Build

Requires a Rust toolchain (1.75+) and the usual Linux GUI build dependencies for
`eframe`/`glow`.

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev \
  libxkbcommon-x11-0 libwayland-dev libx11-dev libgl1-mesa-dev \
  libegl1-mesa-dev libxcursor-dev libxrandr-dev libxi-dev
cargo build --release
./target/release/terminal-f
```

Cross-platform (`x11` and `wayland` features are both enabled).

### GitHub Codespaces

The repo ships a devcontainer with the GUI build dependencies. Open
[codespaces.new/bibobonking/LinuxFern](https://codespaces.new/bibobonking/LinuxFern),
then:

```sh
cd TerminalF
cargo build
```

The container also enables the `desktop-lite` feature, so you can preview the
GUI on port `6080` (noVNC) without a local GPU.

## Install

```sh
./install.sh
```

The script builds the release binary, installs it to `~/.local/bin`, and adds a
desktop entry and icon under `~/.local/share`. Adjust `PREFIX` or pass
`--system` for a system-wide install.

## Configuration

`~/.config/terminal-f/config.json`:

```json
{
  "shell": null,
  "font_size": 14.0,
  "padding": 10.0,
  "scrollback": 10000,
  "theme": "fern",
  "cursor_style": "block",
  "cursor_blink": true
}
```

`shell: null` means `$SHELL`, falling back to `/bin/bash`. Settings changes are
written when the settings dialog closes; font-size shortcuts save immediately.

## How it is put together

| File | Responsibility |
| --- | --- |
| `src/main.rs` | Native window setup, undecorated viewport, icon |
| `src/app.rs` | Tabs, pane tree, rendering, input, palette, settings |
| `src/terminal.rs` | PTY spawn/read/write, VT parsing, selection, mouse encoding |
| `src/theme.rs` | Palettes, egui style, fern mark and colour helpers |
| `src/config.rs` | Load/save and clamping of the JSON config |

The pane layout is a small tree (`PaneNode`) of leaves and splits. Each leaf owns
a `Session`; splits store a ratio keyed by a stable split id, so resizing the
window or dragging a divider does not lose the layout.

## Status

Early but usable. Things that are not there yet: tab reordering by drag, search,
hyperlinks, ligatures, sixel/kitty graphics, and portal-based accent colours.
Windows is not a target; the code does not assume Linux, but only Linux is
tested.

## Licence

MIT, same as the rest of LinuxFern. See [../LICENSE](../LICENSE).
