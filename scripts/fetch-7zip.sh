#!/bin/sh
# Fetches 7-Zip's console program (7zz) for the macOS app and the Linux packages, as fetch-7zip.ps1 does for Windows: the official
# archive from 7-zip.org, a fixed version, checked against its SHA-256.
# Usage: scripts/fetch-7zip.sh <mac|linux-x64|linux-arm64> <folder>     writes <folder>/7zz and <folder>/License.txt
# To move to a newer 7-Zip, change VERSION and the sums together (and in fetch-7zip.ps1).
set -eu
VERSION=26.03
case "$1" in
    mac) SHA256=5ca87677072c59f5602e5c49baa27d4694bacd2259b4e507f0094249d4281480 ;;
    linux-x64) SHA256=dc99eff5008f1ab79bd7084c68513701547a808a89502bf4133683535ab3c695 ;;
    linux-arm64) SHA256=2389ba20e4d8295e8709c20b6263b69bd1ec4972fe38a04ad7a1badbf595b996 ;;
    *) echo "unknown system: $1" >&2; exit 2 ;;
esac
DEST="$2"
MARK="$VERSION $1"
[ "$(cat "$DEST/VERSION" 2>/dev/null || true)" = "$MARK" ] && exit 0
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
FILE="7z$(echo "$VERSION" | tr -d .)-$1.tar.xz"
curl -fsSL --retry 3 -o "$WORK/$FILE" "https://www.7-zip.org/a/$FILE"
if command -v sha256sum >/dev/null; then SUM="$(sha256sum "$WORK/$FILE" | cut -d' ' -f1)"; else SUM="$(shasum -a 256 "$WORK/$FILE" | cut -d' ' -f1)"; fi
[ "$SUM" = "$SHA256" ] || { echo "$FILE: SHA-256 is $SUM, expected $SHA256" >&2; exit 1; }
tar -xJf "$WORK/$FILE" -C "$WORK" 7zz License.txt
mkdir -p "$DEST"
install -m 755 "$WORK/7zz" "$DEST/7zz"
install -m 644 "$WORK/License.txt" "$DEST/License.txt"
echo "$MARK" > "$DEST/VERSION"
echo "7-Zip $VERSION ($1) is in $DEST"
