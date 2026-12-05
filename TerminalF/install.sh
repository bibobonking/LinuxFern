#!/usr/bin/env bash
# Build and install TerminalF.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$here"

system=0
for arg in "$@"; do
  case "$arg" in
    --system) system=1 ;;
    -h|--help)
      echo "usage: ./install.sh [--system]"
      exit 0
      ;;
    *)
      echo "unknown argument: $arg" >&2
      exit 1
      ;;
  esac
done

if [[ $system -eq 1 ]]; then
  bin_dir="/usr/local/bin"
  share_dir="/usr/local/share"
  maybe_sudo=("sudo")
else
  bin_dir="${HOME}/.local/bin"
  share_dir="${HOME}/.local/share"
  maybe_sudo=()
fi

echo "Building release binary..."
cargo build --release

echo "Installing to ${bin_dir} and ${share_dir}"
"${maybe_sudo[@]}" install -Dm755 target/release/terminal-f "${bin_dir}/terminal-f"
"${maybe_sudo[@]}" install -Dm644 assets/terminal-f.desktop \
  "${share_dir}/applications/terminal-f.desktop"
"${maybe_sudo[@]}" install -Dm644 assets/terminal-f.svg \
  "${share_dir}/icons/hicolor/scalable/apps/terminal-f.svg"

command -v update-desktop-database >/dev/null 2>&1 \
  && "${maybe_sudo[@]}" update-desktop-database "${share_dir}/applications" || true
command -v gtk-update-icon-cache >/dev/null 2>&1 \
  && "${maybe_sudo[@]}" gtk-update-icon-cache -f -t "${share_dir}/icons/hicolor" || true

echo "Done. Run 'terminal-f'."
