#!/usr/bin/env bash
# Builds an RPM of Moon Explorer from this tree, for the machine it runs on (x86_64 or aarch64).
# Usage: packaging/linux/build-rpm.sh
# Output: target/linux-rpm/rpmbuild/RPMS/<arch>/moon-explorer-<version>-1[.dist].<arch>.rpm
#
# Needs rpmbuild (package rpm-build on Fedora/RHEL) and a working cargo release build.
set -euo pipefail

ROOT="$(cd "$(dirname "$(readlink -f "$0")")/../.." && pwd)"
cd "$ROOT"

VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
# RPM orders a pre-release before the final release with '~' (0.7.0 < 1.3.0).
RPMVER="${VER/-/\~}"

cargo build --release --locked -p rf-app --bin moon-explorer --bin directlook

TOP="$ROOT/target/linux-rpm/rpmbuild"
rm -rf "$TOP"
mkdir -p "$TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
install -m 755 target/release/moon-explorer "$TOP/SOURCES/moon-explorer"
install -m 755 target/release/directlook "$TOP/SOURCES/directlook"
# 7-Zip, the second archive engine (Moon Zip's): crates/rf-archive/src/sevenzip.rs looks for it here
case "$(uname -m)" in aarch64) SEVEN=linux-arm64 ;; *) SEVEN=linux-x64 ;; esac
scripts/fetch-7zip.sh "$SEVEN" "$ROOT/target/7zip-$SEVEN"
install -m 755 "$ROOT/target/7zip-$SEVEN/7zz" "$TOP/SOURCES/7zz"
install -m 644 "$ROOT/target/7zip-$SEVEN/License.txt" "$TOP/SOURCES/7-Zip-License.txt"
install -m 644 packaging/linux/moon-explorer.desktop "$TOP/SOURCES/moon-explorer.desktop"
install -m 644 crates/rf-app/assets/moon-explorer.png "$TOP/SOURCES/moon-explorer.png"
install -m 644 crates/rf-app/assets/moon-explorer.svg "$TOP/SOURCES/moon-explorer.svg"
install -m 644 packaging/linux/copyright "$TOP/SOURCES/copyright"
cp packaging/linux/moon-explorer.spec "$TOP/SPECS/moon-explorer.spec"

RPMBUILD_EXTRA=()
if [ -n "${RPM_DIST:-}" ]; then
  RPMBUILD_EXTRA=(--define "dist $RPM_DIST")
fi
rpmbuild -bb \
  --define "_topdir $TOP" \
  --define "rfver $RPMVER" \
  "${RPMBUILD_EXTRA[@]}" \
  "$TOP/SPECS/moon-explorer.spec"

find "$TOP/RPMS" -name '*.rpm' -print
