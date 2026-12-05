#!/usr/bin/env bash
# Installs FernTray into your real GNOME session.
set -euo pipefail
HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
DEST="${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/ferntray@bibobon"
mkdir -p "$DEST"
cp -r "$HERE/ferntray@bibobon/." "$DEST/"
echo "Installed. Log out and back in, then run:"
echo "  gnome-extensions enable ferntray@bibobon"
