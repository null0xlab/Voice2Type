#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="${VERSION:-0.1.0}"
ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"
OUT="$ROOT/dist/linux"
STAGE="$OUT/voice2type_${VERSION}_${ARCH}"

cargo build --release --manifest-path "$ROOT/Cargo.toml"
rm -rf "$STAGE"
mkdir -p "$STAGE/DEBIAN" "$STAGE/usr/bin" "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor/256x256/apps" "$STAGE/usr/share/doc/voice2type"

install -m 755 "$ROOT/target/release/voice2type" "$STAGE/usr/bin/voice2type"
install -m 644 "$ROOT/packaging/linux/voice2type.desktop" "$STAGE/usr/share/applications/voice2type.desktop"
install -m 644 "$ROOT/assets/logo/png/voice2type-256.png" "$STAGE/usr/share/icons/hicolor/256x256/apps/voice2type.png"
install -m 644 "$ROOT/LICENSE" "$STAGE/usr/share/doc/voice2type/LICENSE"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: voice2type
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Maintainer: Voice2Type contributors
Depends: libgtk-3-0, libayatana-appindicator3-1 | libappindicator3-1, libasound2 | libasound2t64
Description: Local voice typing with TinyASR speech recognition
 Voice2Type is a local-only desktop voice-typing app with offline speech
 recognition packs and a floating microphone control.
EOF

dpkg-deb --build --root-owner-group "$STAGE" "$OUT/Voice2Type-${VERSION}-${ARCH}.deb"
tar -C "$ROOT/target/release" -czf "$OUT/Voice2Type-${VERSION}-linux-${ARCH}.tar.gz" voice2type
rm -rf "$STAGE"
echo "Packaged Linux builds into $OUT"
