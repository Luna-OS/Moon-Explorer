#!/bin/bash
# Builds the Mac release into build/Releases, as release.yml does for Windows:
#   1. build.sh, for Apple silicon and Intel in one app (the version comes from the
#      workspace Cargo.toml);
#   2. vpk download: the previous osx release, so the new one gets a delta package;
#   3. vpk pack, channel osx: the app with Velopack's updater inside (signed with a Developer
#      ID and notarized, profile "moon-explorer", when this Mac has them; else ad-hoc signed), as a .nupkg, releases.osx.json and
#      moon-explorer-osx-Portable.zip;
#   4. make-dmg.sh: that app in moon-explorer-mac.dmg, signed and notarized too.
# Upload afterwards, once the Windows workflow has made the release:
#   cd build/Releases && gh release upload vX.Y.Z moon-explorer-X.Y.Z-osx-*.nupkg releases.osx.json \
#       assets.osx.json RELEASES-osx moon-explorer-osx-Portable.zip ../moon-explorer-mac.dmg
# (not the previous version's full package, which vpk download fetched to make the delta)
# Needs vpk 1.2.161, the version release.yml uses: dotnet tool install -g vpk --version 1.2.161
set -euo pipefail
cd "$(dirname "$0")/.."
REPO=https://github.com/Luna-OS/Moon-Explorer
OUT=build/Releases
export PATH="$PATH:$HOME/.dotnet/tools"
# Homebrew's dotnet@8 is keg-only: vpk needs to be told where the runtime is
[ -d /opt/homebrew/opt/dotnet@8/libexec ] && export DOTNET_ROOT="${DOTNET_ROOT:-/opt/homebrew/opt/dotnet@8/libexec}"
command -v vpk >/dev/null || { echo "vpk not found: dotnet tool install -g vpk --version 1.2.161" >&2; exit 1; }

RF_UNIVERSAL=1 ./build.sh
VERSION="$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' build/moon-explorer.app/Contents/Info.plist)"
ID="$(security find-identity -v -p codesigning | awk '/"Developer ID Application: / { print $2; exit }')"
# (without a Developer ID certificate, as on the GitHub runner, the app stays ad-hoc signed and not notarized)
[ -n "$ID" ] || echo "no Developer ID Application certificate: ad-hoc signed, not notarized" >&2

rm -rf "$OUT"
mkdir -p "$OUT"
# (none yet for the first Mac release: then there is simply no delta)
vpk download github --repoUrl "$REPO" -c osx -o "$OUT" ${GITHUB_TOKEN:+--token "$GITHUB_TOKEN"} || true
# RF_TRIAL (the CI's trial build, never a release): between a release and the next version bump this version is already out, and vpk
# pack refuses it beside the downloaded one. Then pack without a delta.
if [ -n "${RF_TRIAL:-}" ]; then
    for full in "$OUT"/moon-explorer-*-osx-full.nupkg; do
        [ -e "$full" ] || continue
        out_already="$(basename "$full" -osx-full.nupkg)"
        out_already="${out_already#moon-explorer-}"
        if [ "$(printf '%s\n' "$VERSION" "$out_already" | sort -V | tail -1)" = "$out_already" ]; then
            echo "trial build: $out_already is released already, so no delta for $VERSION" >&2
            rm -rf "$OUT"
            mkdir -p "$OUT"
            break
        fi
    done
fi

# no Developer ID Installer certificate: no .pkg, the .dmg below is the installer
# (without a Developer ID, vpk signs ad-hoc ("-"): it adds its updater to the app after build.sh signed it, and an app left with
# that broken signature is "damaged" to macOS, which then offers only the bin)
SIGN=(--signAppIdentity "-" --signEntitlements moon-explorer.entitlements)
[ -n "$ID" ] && SIGN=(--signAppIdentity "$ID" --signEntitlements moon-explorer.entitlements --notaryProfile moon-explorer)
vpk pack -u moon-explorer -v "$VERSION" -c osx -o "$OUT" -p build/moon-explorer.app -e RustyFiles \
    --packTitle "Moon Explorer" --packAuthors "Luna-OS" -i build/moon-explorer.app/Contents/Resources/AppIcon.icns \
    ${SIGN[@]+"${SIGN[@]}"} --noInst

# the disk image carries the app vpk made (it has the updater in it)
rm -rf build/vpk-app
mkdir -p build/vpk-app
ditto -x -k "$OUT/moon-explorer-osx-Portable.zip" build/vpk-app
VPK_APP="$(find build/vpk-app -maxdepth 1 -name '*.app' | head -1)"
# the signature must cover everything in the app (this is what the update packages carry too)
codesign --verify --deep --strict --verbose=2 "$VPK_APP"
APP="$VPK_APP" tools/make-dmg.sh
ls -la "$OUT" build/moon-explorer-mac.dmg
