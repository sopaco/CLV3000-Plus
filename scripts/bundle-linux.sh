#!/usr/bin/env bash
# Package CLV3000 Plus for Linux.
#
# Produces:
#   * a relocatable tarball with the standard FHS layout
#   * a .deb package when dpkg-deb is available (Debian/Ubuntu)
#
# Both use the same layout:
#   usr/bin/clv3000-plus
#   usr/share/applications/io.github.sopaco.CLV3000-Plus.desktop
#   usr/share/icons/hicolor/512x512/apps/io.github.sopaco.CLV3000-Plus.png
#   usr/share/metainfo/io.github.sopaco.CLV3000-Plus.metainfo.xml
#
# The desktop file, AppStream metadata and icon are the same files the Flatpak
# manifest installs (see `data/`), so the native packages and the sandboxed
# build describe the app identically.
#
# Users can extract the tarball anywhere and run the binary directly, or
# install the .deb with `sudo apt install ./clv3000-plus_<version>_<arch>.deb`.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_ID="io.github.sopaco.CLV3000-Plus"
BIN_NAME="clv3000-plus"
MAINTAINER="Sopaco <sopaco@users.noreply.github.com>"
HOMEPAGE="https://github.com/sopaco/CLV3000-Plus"
# Honor CARGO_TARGET_DIR so the script works in CI and with shared caches.
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
BINARY="$TARGET_DIR/release/$BIN_NAME"
# Packaging metadata has a single source of truth in `data/`; the icon lives
# there under its hicolor install path so the Flatpak can copy the tree as-is.
DESKTOP_SRC="$ROOT/data/$APP_ID.desktop"
METAINFO_SRC="$ROOT/data/$APP_ID.metainfo.xml"
ICON_SRC="$ROOT/data/icons/hicolor/512x512/apps/$APP_ID.png"

VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)"
if [[ -z "$VERSION" ]]; then
  echo "cannot read workspace version from Cargo.toml" >&2
  exit 1
fi

case "$(uname -m)" in
  x86_64 | amd64)
    ARCH="x86_64"
    DEB_ARCH="amd64"
    ;;
  aarch64 | arm64)
    ARCH="aarch64"
    DEB_ARCH="arm64"
    ;;
  *)
    ARCH="$(uname -m)"
    DEB_ARCH="$ARCH"
    ;;
esac

STAGE="$TARGET_DIR/release/${BIN_NAME}-${VERSION}-linux-${ARCH}"
TARBALL="$TARGET_DIR/release/${BIN_NAME}-${VERSION}-linux-${ARCH}.tar.gz"

cd "$ROOT"
cargo build -p clv-app --release

if [[ ! -f "$BINARY" ]]; then
  echo "built executable not found: $BINARY" >&2
  exit 1
fi
for f in "$ICON_SRC" "$DESKTOP_SRC" "$METAINFO_SRC"; do
  if [[ ! -f "$f" ]]; then
    echo "missing packaging file: $f" >&2
    exit 1
  fi
done

rm -rf "$STAGE" "$TARBALL"
mkdir -p "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/metainfo" \
  "$STAGE/usr/share/icons/hicolor/512x512/apps"

install -m 0755 "$BINARY" "$STAGE/usr/bin/$BIN_NAME"
install -m 0644 "$ICON_SRC" "$STAGE/usr/share/icons/hicolor/512x512/apps/$APP_ID.png"
install -m 0644 "$DESKTOP_SRC" "$STAGE/usr/share/applications/$APP_ID.desktop"
install -m 0644 "$METAINFO_SRC" "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"

tar -C "$STAGE" -czf "$TARBALL" .
echo "Built $TARBALL"

# --- Debian package ---------------------------------------------------------
# Skipped on distributions without dpkg-deb; the tarball remains usable.
if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "dpkg-deb not found; skipped .deb" >&2
  exit 0
fi

DEB_STAGE="$TARGET_DIR/release/${BIN_NAME}_${VERSION}_${DEB_ARCH}"
DEB_FILE="$TARGET_DIR/release/${BIN_NAME}_${VERSION}_${DEB_ARCH}.deb"
rm -rf "$DEB_STAGE" "$DEB_FILE"
mkdir -p "$DEB_STAGE/DEBIAN" "$DEB_STAGE/usr/share/doc/$BIN_NAME"
cp -a "$STAGE/usr" "$DEB_STAGE/"
install -m 0644 "$ROOT/LICENSE" "$DEB_STAGE/usr/share/doc/$BIN_NAME/copyright"

# Let dpkg compute the exact runtime library dependencies when possible.
# The fallback keeps the package installable on Debian-family hosts without
# shlibs metadata. Only X11/XCB and xkbcommon are linked directly; the Vulkan
# loader and the Wayland client are loaded at runtime, hence Recommends.
DEPENDS=""
if command -v dpkg-shlibdeps >/dev/null 2>&1; then
  SHLIB_WORK="$(mktemp -d)"
  mkdir -p "$SHLIB_WORK/debian"
  cat >"$SHLIB_WORK/debian/control" <<EOF
Source: $BIN_NAME
Section: utils
Priority: optional
Maintainer: $MAINTAINER

Package: $BIN_NAME
Architecture: any
EOF
  DEPENDS="$(
    cd "$SHLIB_WORK" &&
      dpkg-shlibdeps -O "$DEB_STAGE/usr/bin/$BIN_NAME" 2>/dev/null |
      sed -n 's/^shlibs:Depends=//p'
  )" || DEPENDS=""
  rm -rf "$SHLIB_WORK"
fi
if [[ -z "$DEPENDS" ]]; then
  DEPENDS="libc6, libgcc-s1, libxcb1, libxcb-xkb1, libxkbcommon0, libxkbcommon-x11-0"
fi

INSTALLED_SIZE="$(du -sk "$DEB_STAGE/usr" | cut -f1)"
cat >"$DEB_STAGE/DEBIAN/control" <<EOF
Package: $BIN_NAME
Version: $VERSION
Architecture: $DEB_ARCH
Maintainer: $MAINTAINER
Section: utils
Priority: optional
Installed-Size: $INSTALLED_SIZE
Depends: $DEPENDS
Recommends: libvulkan1
Homepage: $HOMEPAGE
Description: disk cleanup utility for build caches and large files
 CLV3000 Plus finds project build artifacts, toolchain caches,
 agent session residue and large files, then moves the selected
 items to the recycle bin for review.
EOF

# `dpkg-deb` does not run debhelper triggers, so refresh the desktop, icon and
# AppStream caches explicitly after install/removal.
cat >"$DEB_STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
# Packages up to 1.5.1 shipped the desktop file and icon under the binary name.
# They are not part of this package's file list any more, so dpkg would leave
# them behind and users would see two launchers.
rm -f /usr/share/applications/clv3000-plus.desktop
rm -f /usr/share/icons/hicolor/512x512/apps/clv3000-plus.png
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
if command -v appstreamcli >/dev/null 2>&1; then
  appstreamcli refresh-cache --force >/dev/null 2>&1 || true
fi
exit 0
EOF
cat >"$DEB_STAGE/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
chmod 0755 "$DEB_STAGE/DEBIAN/postinst" "$DEB_STAGE/DEBIAN/postrm"

if dpkg-deb --help 2>&1 | grep -q -- "--root-owner-group"; then
  dpkg-deb --root-owner-group --build "$DEB_STAGE" "$DEB_FILE" >/dev/null
elif command -v fakeroot >/dev/null 2>&1; then
  fakeroot dpkg-deb --build "$DEB_STAGE" "$DEB_FILE" >/dev/null
else
  dpkg-deb --build "$DEB_STAGE" "$DEB_FILE" >/dev/null
fi
echo "Built $DEB_FILE"
