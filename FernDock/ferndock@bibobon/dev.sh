#!/usr/bin/env bash
# Test FernDock in a separate GNOME Shell window, no logout needed.
# Usage: put this file next to extension.js, then run: bash dev.sh
set -euo pipefail

UUID="ferndock@bibobon"
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST="$HOME/.local/share/gnome-shell/extensions/$UUID"

mkdir -p "$DEST"
if [ ! "$SRC" -ef "$DEST" ]; then
    cp -r "$SRC"/*.js "$SRC/metadata.json" "$SRC/stylesheet.css" "$SRC/schemas" "$DEST/"
fi

if command -v glib-compile-schemas >/dev/null; then
    glib-compile-schemas "$DEST/schemas"
fi

gnome-extensions enable "$UUID" 2>/dev/null ||
    echo "Could not enable $UUID yet; enable it inside the test window."

VERSION="$(gnome-shell --version | grep -oE '[0-9]+' | head -n1)"
if [ "$VERSION" -ge 49 ]; then
    # Needs the Mutter devkit package from your distro
    exec dbus-run-session gnome-shell --devkit --wayland
else
    exec dbus-run-session -- gnome-shell --nested --wayland
fi
