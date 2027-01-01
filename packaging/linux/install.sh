#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BINARY="${VOICE2TYPE_BINARY:-$ROOT/target/release/voice2type}"
DESKTOP_SHORTCUT=0

for arg in "$@"; do
  case "$arg" in
    --prefix=*) PREFIX="${arg#--prefix=}" ;;
    --binary=*) BINARY="${arg#--binary=}" ;;
    --desktop-shortcut) DESKTOP_SHORTCUT=1 ;;
    -h|--help)
      printf 'Usage: %s [--prefix=DIR] [--binary=PATH] [--desktop-shortcut]\n' "$0"
      printf 'Installs Voice2Type from a tarball or source build into PREFIX (default: ~/.local).\n'
      printf 'The .deb package is installed with: sudo apt install ./Voice2Type-0.1.0-amd64.deb\n'
      exit 0
      ;;
    *)
      printf 'Unknown option: %s\n' "$arg" >&2
      exit 2
      ;;
  esac
done

if [ ! -f "$BINARY" ]; then
  printf 'Voice2Type binary not found at %s. Build it first with cargo build --release or pass --binary=PATH.\n' "$BINARY" >&2
  exit 1
fi

if command -v voice2type >/dev/null 2>&1; then
  voice2type --quit >/dev/null 2>&1 || true
fi
pkill -x voice2type >/dev/null 2>&1 || true

install -d "$PREFIX/bin" "$PREFIX/share/applications" "$PREFIX/share/doc/voice2type"
install -m 755 "$BINARY" "$PREFIX/bin/voice2type"
install -m 644 "$ROOT/LICENSE" "$PREFIX/share/doc/voice2type/LICENSE"
for size in 16 24 32 48 64 128 256 512; do
  source_icon="$ROOT/assets/logo/png/voice2type-${size}.png"
  if [ -f "$source_icon" ]; then
    install -d "$PREFIX/share/icons/hicolor/${size}x${size}/apps"
    install -m 644 "$source_icon" "$PREFIX/share/icons/hicolor/${size}x${size}/apps/voice2type.png"
  fi
done
desktop_target="$PREFIX/share/applications/voice2type.desktop"
sed "s|^Exec=voice2type$|Exec=$PREFIX/bin/voice2type|" "$ROOT/packaging/linux/voice2type.desktop" > "$desktop_target"
chmod 644 "$desktop_target"

if [ "$DESKTOP_SHORTCUT" -eq 1 ]; then
  desktop_dir="$(xdg-user-dir DESKTOP 2>/dev/null || printf '%s/Desktop' "$HOME")"
  if [ -d "$desktop_dir" ]; then
    cp "$desktop_target" "$desktop_dir/Voice2Type.desktop"
    chmod 755 "$desktop_dir/Voice2Type.desktop"
    printf 'Created desktop shortcut at %s\n' "$desktop_dir/Voice2Type.desktop"
  fi
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d "$PREFIX/share/icons/hicolor" ]; then
  gtk-update-icon-cache "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

printf 'Installed Voice2Type to %s\n' "$PREFIX/bin/voice2type"
printf 'Application menu entries and icons were written under %s.\n' "$PREFIX/share"
printf 'Uninstall with: %s/packaging/linux/uninstall.sh\n' "$ROOT"
