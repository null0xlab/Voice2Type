#!/usr/bin/env bash
set -euo pipefail

DELETE_DATA=0
APP_PATH="${VOICE2TYPE_APP:-/Applications/Voice2Type.app}"
for arg in "$@"; do
  case "$arg" in
    --delete-data) DELETE_DATA=1 ;;
    --keep-data) DELETE_DATA=0 ;;
    --app=*) APP_PATH="${arg#--app=}" ;;
    -h|--help)
      printf 'Usage: %s [--delete-data|--keep-data] [--app=/path/to/Voice2Type.app]\n' "$0"
      printf 'Removes Voice2Type.app, its LaunchAgent autostart entry and optionally its profile.\n'
      exit 0
      ;;
  esac
done

pkill -x voice2type >/dev/null 2>&1 || true
sleep 1

SUPPORT_DIR="$HOME/Library/Application Support/dev.voice2type.Voice2Type"
CACHE_DIR="$HOME/Library/Caches/dev.voice2type.Voice2Type"
PREFS_FILE="$HOME/Library/Preferences/dev.voice2type.Voice2Type.plist"
AGENT_FILE="$HOME/Library/LaunchAgents/Voice2Type.plist"

remove_path() {
  local target="$1"
  if [ -e "$target" ] || [ -L "$target" ]; then
    rm -rf -- "$target"
    printf 'Removed %s\n' "$target"
  fi
}

remove_path "$APP_PATH"
if [ "$APP_PATH" = "/Applications/Voice2Type.app" ]; then
  remove_path "$HOME/Applications/Voice2Type.app"
fi
if [ -f "$AGENT_FILE" ]; then
  launchctl bootout "gui/$(id -u)" "$AGENT_FILE" >/dev/null 2>&1 || launchctl unload "$AGENT_FILE" >/dev/null 2>&1 || true
  remove_path "$AGENT_FILE"
fi

if [ "$DELETE_DATA" -eq 0 ] && [ -t 0 ]; then
  printf 'Also delete downloaded language models and settings in:\n'
  printf '  %s\n' "$SUPPORT_DIR"
  printf '  %s\n' "$CACHE_DIR"
  read -r -p 'Delete models and settings? [y/N] ' answer || answer="n"
  case "$answer" in
    y|Y|yes|YES) DELETE_DATA=1 ;;
  esac
fi

if [ "$DELETE_DATA" -eq 1 ]; then
  remove_path "$SUPPORT_DIR"
  remove_path "$CACHE_DIR"
  remove_path "$PREFS_FILE"
  defaults delete dev.voice2type.Voice2Type >/dev/null 2>&1 || true
else
  printf 'Kept models and settings (remove %s and %s manually to delete them).\n' "$SUPPORT_DIR" "$CACHE_DIR"
fi

printf 'Voice2Type was uninstalled.\n'
