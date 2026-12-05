#!/usr/bin/env bash
# Extra system packages needed to compile TerminalF (eframe / glow) headlessly.
set -euo pipefail

sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  build-essential pkg-config \
  libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev libx11-dev \
  libgl1-mesa-dev libegl1-mesa-dev \
  libxcursor-dev libxrandr-dev libxi-dev

# Warm the cargo registry so the first build in a fresh Codespace is quicker.
if [ -d /workspaces/LinuxFern/TerminalF ]; then
  cd /workspaces/LinuxFern/TerminalF
  cargo fetch || true
fi
