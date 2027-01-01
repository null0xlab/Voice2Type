#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SOURCE_APP="${VOICE2TYPE_APP_SOURCE:-$ROOT/dist/macos/Voice2Type.app}"
DEST_APP=""

for arg in "$@"; do
  case "$arg" in
    --source=*) SOURCE_APP="${arg#--source=}" ;;
    --dest=*) DEST_APP="${arg#--dest=}" ;;
    -h|--help)
      printf 'Usage: %s [--source=/path/to/Voice2Type.app] [--dest=/Applications/Voice2Type.app]\n' "$0"
      printf 'Installs Voice2Type.app for the current user (default: ~/Applications/Voice2Type.app).\n'
      exit 0
      ;;
    *)
      printf 'Unknown option: %s\n' "$arg" >&2
      exit 2
      ;;
  esac
done

if [ ! -d "$SOURCE_APP" ]; then
  printf 'Voice2Type.app not found at %s. Build it first with packaging/macos/build.sh or pass --source=PATH.\n' "$SOURCE_APP" >&2
  exit 1
fi

if [ -z "$DEST_APP" ]; then
  if [ -w /Applications ]; then
    DEST_APP="/Applications/Voice2Type.app"
  else
    DEST_APP="$HOME/Applications/Voice2Type.app"
  fi
fi

if command -v pgrep >/dev/null 2>&1; then
  pkill -x voice2type >/dev/null 2>&1 || true
  sleep 1
fi

mkdir -p "$(dirname "$DEST_APP")"
rm -rf "$DEST_APP"
ditto "$SOURCE_APP" "$DEST_APP"
xattr -dr com.apple.quarantine "$DEST_APP" >/dev/null 2>&1 || true

printf 'Installed Voice2Type at %s\n' "$DEST_APP"
printf 'Uninstall with: VOICE2TYPE_APP=%q %s/packaging/macos/uninstall.sh\n' "$DEST_APP" "$ROOT"
