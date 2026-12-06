#!/usr/bin/env bash
# Package CLV3000 Plus for Linux.
#
# Produces a relocatable tarball with the standard FHS layout:
#   usr/bin/clv3000-plus
#   usr/share/applications/clv3000-plus.desktop
#   usr/share/icons/hicolor/512x512/apps/clv3000-plus.png
#
# Users can extract it anywhere and run the binary directly, or copy the
# contents into `/usr/local` (`sudo tar -C /usr/local -xzf ...`) to get a
# desktop entry. No signing step is required on Linux.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="CLV3000 Plus"
BIN_NAME="clv3000-plus"
# Honor CARGO_TARGET_DIR so the script works in CI and with shared caches.
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
BINARY="$TARGET_DIR/release/$BIN_NAME"
ICON_SRC="$ROOT/assets/icons/icon_app.png"

VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)"
if [[ -z "$VERSION" ]]; then
  echo "cannot read workspace version from Cargo.toml" >&2
  exit 1
fi

case "$(uname -m)" in
  x86_64 | amd64) ARCH="x86_64" ;;
  aarch64 | arm64) ARCH="aarch64" ;;
  *) ARCH="$(uname -m)" ;;
esac

STAGE="$TARGET_DIR/release/${BIN_NAME}-${VERSION}-linux-${ARCH}"
TARBALL="$TARGET_DIR/release/${BIN_NAME}-${VERSION}-linux-${ARCH}.tar.gz"

cd "$ROOT"
cargo build -p clv-app --release

if [[ ! -f "$BINARY" ]]; then
  echo "built executable not found: $BINARY" >&2
  exit 1
fi
if [[ ! -f "$ICON_SRC" ]]; then
  echo "missing icon: $ICON_SRC" >&2
  exit 1
fi

rm -rf "$STAGE" "$TARBALL"
mkdir -p "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor/512x512/apps"

install -m 0755 "$BINARY" "$STAGE/usr/bin/$BIN_NAME"
install -m 0644 "$ICON_SRC" "$STAGE/usr/share/icons/hicolor/512x512/apps/$BIN_NAME.png"

cat >"$STAGE/usr/share/applications/$BIN_NAME.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=${APP_NAME}
Comment=Find and clean build caches, agent residue and large files
Exec=${BIN_NAME}
Icon=${BIN_NAME}
Terminal=false
Categories=Utility;System;Filesystem;
Keywords=cleanup;disk;cache;storage;
StartupNotify=true
EOF

tar -C "$STAGE" -czf "$TARBALL" .
echo "Built $TARBALL"
