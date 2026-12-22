#!/usr/bin/env bash
# Builds a Debian package of Moon Explorer from this tree, for the machine it runs on (amd64 or arm64).
# Usage: packaging/linux/build-deb.sh
# Output: target/linux-deb/moon_explorer_<version>_<amd64|arm64>.deb
set -euo pipefail

ROOT="$(cd "$(dirname "$(readlink -f "$0")")/../.." && pwd)"
cd "$ROOT"

VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
# Debian versions order a pre-release before the final release with '~' (0.7.0 < 1.3.0).
DEBVER="${VER/-/\~}"
# The package is for the machine that builds it: cargo builds for the host (issue 3943: arm64 too).
DEBARCH="$(dpkg --print-architecture)"

cargo build --release --locked -p rf-app --bin moon-explorer --bin directlook

OUT_DIR="$ROOT/target/linux-deb"
STAGE="$OUT_DIR/moon_explorer_${DEBVER}_${DEBARCH}"
rm -rf "$STAGE"
mkdir -p "$STAGE/DEBIAN" \
         "$STAGE/usr/bin" \
         "$STAGE/usr/share/applications" \
         "$STAGE/usr/share/icons/hicolor/256x256/apps" \
         "$STAGE/usr/share/icons/hicolor/scalable/apps" \
         "$STAGE/usr/share/doc/moon-explorer"

install -m 755 target/release/moon-explorer "$STAGE/usr/bin/moon-explorer"
install -m 755 target/release/directlook "$STAGE/usr/bin/directlook"
# 7-Zip, the second archive engine (Moon Zip's): crates/rf-archive/src/sevenzip.rs looks for it here
case "$DEBARCH" in arm64) SEVEN=linux-arm64 ;; *) SEVEN=linux-x64 ;; esac
scripts/fetch-7zip.sh "$SEVEN" "$ROOT/target/7zip-$SEVEN"
install -D -m 755 "$ROOT/target/7zip-$SEVEN/7zz" "$STAGE/usr/lib/moon-explorer/7zz"
install -m 644 "$ROOT/target/7zip-$SEVEN/License.txt" "$STAGE/usr/share/doc/moon-explorer/7-Zip-License.txt"
install -m 644 packaging/linux/moon-explorer.desktop "$STAGE/usr/share/applications/moon-explorer.desktop"
install -m 644 crates/rf-app/assets/moon-explorer.png "$STAGE/usr/share/icons/hicolor/256x256/apps/moon-explorer.png"
install -m 644 crates/rf-app/assets/moon-explorer.svg "$STAGE/usr/share/icons/hicolor/scalable/apps/moon-explorer.svg"
install -m 644 packaging/linux/copyright "$STAGE/usr/share/doc/moon-explorer/copyright"

SIZE="$(du -sk "$STAGE/usr" | cut -f1)"
cat > "$STAGE/DEBIAN/control" <<EOF
Package: moon-explorer
Version: ${DEBVER}
Architecture: ${DEBARCH}
Maintainer: Luna-OS <Luna-OS@users.noreply.github.com>
Installed-Size: ${SIZE}
Depends: libc6, libgcc-s1, libxcb1, libxau6, libxdmcp6, libxcb-xkb1, libxkbcommon0, libxkbcommon-x11-0, libbsd0, libmd0, libvulkan1, mesa-vulkan-drivers | vulkan-icd, libwayland-client0, libwayland-egl1, libegl1, fontconfig, fonts-dejavu-core | fonts-noto-core | fonts-liberation2 | fonts-liberation
Recommends: libglib2.0-bin, xdg-utils, gvfs-backends
Section: utils
Priority: optional
Homepage: https://github.com/Luna-OS/Moon-Explorer
Description: A fast file manager, calmly under the moon
  Tabs, dual panes, archives that open like folders and a preview on Space.
  Written in Rust, for Windows, macOS and Linux. Based on rustyfiles (MIT).
EOF

dpkg-deb --root-owner-group --build "$STAGE" "$OUT_DIR/moon_explorer_${DEBVER}_${DEBARCH}.deb"
echo "Built $OUT_DIR/moon_explorer_${DEBVER}_${DEBARCH}.deb"
