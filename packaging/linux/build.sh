#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="${VERSION:-0.1.0}"
ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"
OUT="$ROOT/dist/linux"
STAGE="$OUT/voice2type_${VERSION}_${ARCH}"
TARBALL_DIR="$OUT/voice2type-${VERSION}-linux-${ARCH}"
ICON_SIZES=(16 24 32 48 64 128 256 512 1024)

cargo build --release --manifest-path "$ROOT/Cargo.toml"
rm -rf "$STAGE" "$TARBALL_DIR"
mkdir -p "$STAGE/DEBIAN" "$STAGE/usr/bin" "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor" "$STAGE/usr/share/doc/voice2type"

install -m 755 "$ROOT/target/release/voice2type" "$STAGE/usr/bin/voice2type"
install -m 644 "$ROOT/packaging/linux/voice2type.desktop" "$STAGE/usr/share/applications/voice2type.desktop"
install -m 644 "$ROOT/LICENSE" "$STAGE/usr/share/doc/voice2type/LICENSE"

install_hicolor_icons() {
  local root="$1"
  local size icon
  for size in "${ICON_SIZES[@]}"; do
    icon="$ROOT/assets/logo/png/voice2type-${size}.png"
    if [ ! -f "$icon" ]; then
      printf 'Missing icon asset: %s\n' "$icon" >&2
      exit 1
    fi
    install -d "$root/usr/share/icons/hicolor/${size}x${size}/apps"
    install -m 644 "$icon" "$root/usr/share/icons/hicolor/${size}x${size}/apps/voice2type.png"
  done
}

install_hicolor_icons "$STAGE"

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
rm -rf "$STAGE"

mkdir -p "$TARBALL_DIR/usr/bin" "$TARBALL_DIR/usr/share/applications" "$TARBALL_DIR/usr/share/doc/voice2type"
install -m 755 "$ROOT/target/release/voice2type" "$TARBALL_DIR/usr/bin/voice2type"
install -m 644 "$ROOT/packaging/linux/voice2type.desktop" "$TARBALL_DIR/usr/share/applications/voice2type.desktop"
install -m 644 "$ROOT/LICENSE" "$TARBALL_DIR/usr/share/doc/voice2type/LICENSE"
install_hicolor_icons "$TARBALL_DIR"
tar -C "$OUT" -czf "$OUT/Voice2Type-${VERSION}-linux-${ARCH}.tar.gz" "voice2type-${VERSION}-linux-${ARCH}"
rm -rf "$TARBALL_DIR"

if command -v rpmbuild >/dev/null 2>&1; then
  RPM_TOP="$OUT/rpmbuild"
  RPM_ROOT="$OUT/rpm-root"
  rm -rf "$RPM_TOP" "$RPM_ROOT"
  mkdir -p "$RPM_TOP/BUILD" "$RPM_TOP/RPMS" "$RPM_TOP/SOURCES" "$RPM_TOP/SPECS" "$RPM_TOP/SRPMS" "$RPM_ROOT/usr/bin" "$RPM_ROOT/usr/share/applications" "$RPM_ROOT/usr/share/doc/voice2type"
  install -m 755 "$ROOT/target/release/voice2type" "$RPM_ROOT/usr/bin/voice2type"
  install -m 644 "$ROOT/packaging/linux/voice2type.desktop" "$RPM_ROOT/usr/share/applications/voice2type.desktop"
  install -m 644 "$ROOT/LICENSE" "$RPM_ROOT/usr/share/doc/voice2type/LICENSE"
  install_hicolor_icons "$RPM_ROOT"
  tar -C "$RPM_ROOT" -czf "$RPM_TOP/SOURCES/voice2type-${VERSION}.tar.gz" .
  cat > "$RPM_TOP/SPECS/voice2type.spec" <<EOF
Name: voice2type
Version: ${VERSION}
Release: 1
Summary: Local voice typing with TinyASR speech recognition
License: MIT
URL: https://github.com/null0xlab/Voice2Type
Source0: voice2type-${VERSION}.tar.gz
AutoReqProv: no

%description
Voice2Type is a local-only desktop voice-typing app with offline speech
recognition packs and a floating microphone control.

%prep

%build

%install
mkdir -p %{buildroot}
tar -C %{buildroot} -xzf %{SOURCE0}

%files
/usr/bin/voice2type
/usr/share/applications/voice2type.desktop
/usr/share/icons/hicolor
/usr/share/doc/voice2type/LICENSE
EOF
  rpmbuild --define "_topdir $RPM_TOP" --define "__os_install_post %{nil}" --define "_build_id_links none" -bb "$RPM_TOP/SPECS/voice2type.spec" >/dev/null
  RPM_FILE="$(find "$RPM_TOP/RPMS" -name '*.rpm' -print -quit)"
  if [ -z "$RPM_FILE" ]; then
    printf 'rpmbuild produced no package\n' >&2
    exit 1
  fi
  install -m 644 "$RPM_FILE" "$OUT/Voice2Type-${VERSION}-linux-${ARCH}.rpm"
  rm -rf "$RPM_TOP" "$RPM_ROOT"
else
  printf 'rpmbuild not found; skipping .rpm package\n' >&2
fi

echo "Packaged Linux builds into $OUT"
