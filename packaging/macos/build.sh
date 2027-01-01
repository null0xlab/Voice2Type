#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="${VERSION:-0.1.0}"
OUT="$ROOT/dist/macos"
APP="$OUT/Voice2Type.app"

cargo build --release --manifest-path "$ROOT/Cargo.toml"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 755 "$ROOT/target/release/voice2type" "$APP/Contents/MacOS/voice2type"
install -m 644 "$ROOT/packaging/macos/Info.plist" "$APP/Contents/Info.plist"
install -m 644 "$ROOT/assets/logo/voice2type.icns" "$APP/Contents/Resources/voice2type.icns"
install -m 644 "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
fi
if command -v hdiutil >/dev/null 2>&1; then
  rm -f "$OUT/Voice2Type-${VERSION}.dmg"
  hdiutil create -volname "Voice2Type" -srcfolder "$APP" -ov -format UDZO "$OUT/Voice2Type-${VERSION}.dmg" >/dev/null
fi
ditto -c -k --sequesterRsrc --keepParent "$APP" "$OUT/Voice2Type-${VERSION}.zip"
echo "Packaged macOS builds into $OUT"
