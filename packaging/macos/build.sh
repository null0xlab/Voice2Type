#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="${VERSION:-0.1.0}"
OUT="$ROOT/dist/macos"
APP="$OUT/Voice2Type.app"
STAGE="$OUT/dmg-stage"
mkdir -p "$OUT"
TARGETS="${V2T_MACOS_TARGETS:-}"
BIN=""
if [ -n "$TARGETS" ]; then
  BIN="$OUT/voice2type-universal"
  SUFFIX="universal"
  BIN_INPUTS=()
  for target in $TARGETS; do
    cargo build --release --manifest-path "$ROOT/Cargo.toml" --target "$target"
    BIN_INPUTS+=("$ROOT/target/$target/release/voice2type")
  done
  rm -f "$BIN"
  if [ "${#BIN_INPUTS[@]}" -eq 1 ]; then
    install -m 755 "${BIN_INPUTS[0]}" "$BIN"
  elif command -v lipo >/dev/null 2>&1; then
    lipo -create "${BIN_INPUTS[@]}" -output "$BIN"
  else
    printf 'lipo is required to merge macOS architectures\n' >&2
    exit 1
  fi
else
  cargo build --release --manifest-path "$ROOT/Cargo.toml"
  BIN="$ROOT/target/release/voice2type"
  SUFFIX="$(uname -m)"
fi
RW_DMG="$OUT/Voice2Type-${VERSION}-${SUFFIX}-rw.dmg"
FINAL_DMG="$OUT/Voice2Type-${VERSION}-${SUFFIX}.dmg"
rm -rf "$APP" "$STAGE"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$STAGE/.background"
install -m 755 "$BIN" "$APP/Contents/MacOS/voice2type"
install -m 644 "$ROOT/packaging/macos/Info.plist" "$APP/Contents/Info.plist"
install -m 644 "$ROOT/assets/logo/voice2type.icns" "$APP/Contents/Resources/voice2type.icns"
install -m 644 "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
fi
if command -v hdiutil >/dev/null 2>&1; then
  ditto "$APP" "$STAGE/Voice2Type.app"
  ln -s /Applications "$STAGE/Applications"
  install -m 644 "$ROOT/packaging/macos/dmg-background.png" "$STAGE/.background/background.png"
  install -m 644 "$ROOT/packaging/macos/dmg-background@2x.png" "$STAGE/.background/background@2x.png"
  BACKGROUND_NAME="background.png"
  if command -v tiffutil >/dev/null 2>&1; then
    if tiffutil -cathidpicheck "$STAGE/.background/background.png" "$STAGE/.background/background@2x.png" -out "$STAGE/.background/background.tiff" >/dev/null 2>&1; then
      BACKGROUND_NAME="background.tiff"
    fi
  fi
  rm -f "$RW_DMG" "$FINAL_DMG"
  hdiutil create -volname "Voice2Type" -srcfolder "$STAGE" -ov -format UDRW "$RW_DMG" >/dev/null
  if command -v osascript >/dev/null 2>&1; then
    MOUNT_POINT="$(mktemp -d "${TMPDIR:-/tmp}/voice2type-dmg.XXXXXX")"
    if hdiutil attach "$RW_DMG" -nobrowse -noautoopen -mountpoint "$MOUNT_POINT" >/dev/null; then
      osascript <<APPLESCRIPT >/dev/null 2>&1 || true
tell application "Finder"
  tell disk "Voice2Type"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set the bounds of container window to {200, 140, 860, 588}
    set viewOptions to the icon view options of container window
    set arrangement of viewOptions to not arranged
    set icon size of viewOptions to 128
    set background picture of viewOptions to file ".background:${BACKGROUND_NAME}"
    set position of item "Voice2Type.app" of container window to {176, 248}
    set position of item "Applications" of container window to {484, 248}
    close
    open
    update without registering applications
    delay 1
    close
  end tell
end tell
APPLESCRIPT
      sync
      hdiutil detach "$MOUNT_POINT" >/dev/null 2>&1 || hdiutil detach "$MOUNT_POINT" -force >/dev/null 2>&1 || true
    fi
    rmdir "$MOUNT_POINT" 2>/dev/null || true
  fi
  hdiutil convert "$RW_DMG" -format UDZO -imagekey zlib-level=9 -o "$FINAL_DMG" >/dev/null
  rm -f "$RW_DMG" "$BIN"
  rm -rf "$STAGE"
fi
if [ -n "$TARGETS" ]; then
  rm -f "$BIN"
fi
ditto -c -k --sequesterRsrc --keepParent "$APP" "$OUT/Voice2Type-${VERSION}-${SUFFIX}.zip"
echo "Packaged macOS builds into $OUT"
