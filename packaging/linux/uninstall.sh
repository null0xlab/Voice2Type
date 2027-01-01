#!/usr/bin/env bash
set -euo pipefail

DELETE_DATA=0
PREFIX="${PREFIX:-$HOME/.local}"
for arg in "$@"; do
  case "$arg" in
    --prefix=*) PREFIX="${arg#--prefix=}" ;;
    --delete-data) DELETE_DATA=1 ;;
    --keep-data) DELETE_DATA=0 ;;
    -h|--help)
      printf 'Usage: %s [--prefix=DIR] [--delete-data|--keep-data]\n' "$0"
      printf 'Use --prefix=DIR to match a custom install prefix (default: ~/.local).\n'
      printf 'Removes a manual (tarball) Voice2Type install, its desktop entries and XDG autostart file.\n'
      exit 0
      ;;
  esac
done

DATA_DIRS=(
  "${XDG_CONFIG_HOME:-$HOME/.config}/voice2type"
  "${XDG_DATA_HOME:-$HOME/.local/share}/voice2type"
)

if command -v voice2type >/dev/null 2>&1; then
  voice2type --quit >/dev/null 2>&1 || true
fi
pkill -x voice2type >/dev/null 2>&1 || true

remove_path() {
  local target="$1"
  if [ -e "$target" ] || [ -L "$target" ]; then
    rm -rf -- "$target"
    printf 'Removed %s\n' "$target"
  fi
}

remove_path "$PREFIX/bin/voice2type"
remove_path "$PREFIX/share/applications/voice2type.desktop"
remove_path "$PREFIX/share/doc/voice2type"
for size in 16 24 32 48 64 128 256 512; do
  remove_path "$PREFIX/share/icons/hicolor/${size}x${size}/apps/voice2type.png"
done
if [ "$PREFIX" != "/usr/local" ] && [ "$PREFIX" != "/usr" ]; then
  if [ -w /usr/local/bin ]; then
    remove_path "/usr/local/bin/voice2type"
  fi
  if [ -w /usr/share/applications ]; then
    remove_path "/usr/share/applications/voice2type.desktop"
  fi
  for size in 16 24 32 48 64 128 256 512; do
    if [ -w /usr/share/icons ]; then
      remove_path "/usr/share/icons/hicolor/${size}x${size}/apps/voice2type.png"
    fi
  done
fi
remove_path "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/Voice2Type.desktop"
remove_path "$HOME/.config/autostart/Voice2Type.desktop"
DESKTOP_DIR="$(xdg-user-dir DESKTOP 2>/dev/null || printf '%s/Desktop' "$HOME")"
remove_path "$DESKTOP_DIR/Voice2Type.desktop"

if [ "$DELETE_DATA" -eq 0 ] && [ -t 0 ]; then
  printf 'Also delete downloaded language models and settings in:\n'
  for dir in "${DATA_DIRS[@]}"; do
    printf '  %s\n' "$dir"
  done
  read -r -p 'Delete models and settings? [y/N] ' answer || answer="n"
  case "$answer" in
    y|Y|yes|YES) DELETE_DATA=1 ;;
  esac
fi

if [ "$DELETE_DATA" -eq 1 ]; then
  for dir in "${DATA_DIRS[@]}"; do
    remove_path "$dir"
  done
else
  printf 'Kept models and settings (remove %s and %s manually to delete them).\n' "${DATA_DIRS[0]}" "${DATA_DIRS[1]}"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
fi
printf 'Voice2Type was uninstalled. If it was installed from the .deb package, also run: sudo apt remove voice2type\n'
