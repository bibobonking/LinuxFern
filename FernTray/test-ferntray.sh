#!/usr/bin/env bash
# Runs FernTray in a nested GNOME Shell window with fake tray icons.
# Your real session, settings and extensions are not touched.
#   ./test-ferntray.sh           run (icon layout is kept between runs)
#   ./test-ferntray.sh --clean   forget the saved layout and test settings first
set -euo pipefail

HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
UUID="ferntray@bibobon"
# FERNTRAY_ROOT is passed on to the inner run, which has other XDG folders.
ROOT="${FERNTRAY_ROOT:-${XDG_CACHE_HOME:-$HOME/.cache}/ferntray-test}"
LOG="$ROOT/shell.log"

if [[ "${1:-}" == "--inside" ]]; then
    gsettings set org.gnome.shell disable-user-extensions false
    gsettings set org.gnome.shell enabled-extensions "['$UUID']"
    gsettings set org.gnome.shell disabled-extensions "['ubuntu-appindicators@ubuntu.com']"
    gsettings set org.gnome.shell welcome-dialog-last-shown-version '999'

    # The fake icons wait until FernTray is ready, then register themselves.
    for icon in "Alpha ff5c57" "Beta 5af78e" "Gamma 57c7ff" "Delta f3f99d" \
                "Epsilon ff6ac1" "Zeta ff9f43" "Eta b084ff" "Theta ffffff"; do
        # shellcheck disable=SC2086
        /usr/bin/python3 "$HERE/fake-icons.py" $icon >> "$ROOT/icons.log" 2>&1 &
    done
    trap 'kill $(jobs -p) 2>/dev/null || true' EXIT

    if gnome-shell --help | grep -q -- '--devkit'; then
        MODE=--devkit      # GNOME 49 and newer
    else
        MODE=--nested      # GNOME 48 and older
    fi
    gnome-shell --version > "$LOG"
    gnome-shell "$MODE" --wayland 2>&1 | tee -a "$LOG"
    exit 0
fi

for cmd in gnome-shell dbus-run-session gsettings /usr/bin/python3; do
    command -v "$cmd" >/dev/null || { echo "Missing command: $cmd"; exit 1; }
done
/usr/bin/python3 -c 'from gi.repository import Gio' 2>/dev/null ||
    { echo "Missing Python GObject bindings (python3-gi / python3-gobject)."; exit 1; }

[[ "${1:-}" == "--clean" ]] && rm -rf "$ROOT"

# Separate config and data folders keep the test away from your real desktop.
export XDG_CONFIG_HOME="$ROOT/config" XDG_DATA_HOME="$ROOT/data" XDG_CACHE_HOME="$ROOT/cache"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_DATA_HOME/gnome-shell/extensions"
rm -rf "$XDG_DATA_HOME/gnome-shell/extensions/$UUID"
cp -r "$HERE/$UUID" "$XDG_DATA_HOME/gnome-shell/extensions/"

unset GNOME_SHELL_SESSION_MODE
export MUTTER_DEBUG_DUMMY_MODE_SPECS="${SIZE:-1280x720}"

export FERNTRAY_ROOT="$ROOT"
echo "Log file: $LOG"
gnome-shell --version
exec dbus-run-session -- bash "$HERE/test-ferntray.sh" --inside
