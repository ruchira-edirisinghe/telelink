#!/usr/bin/env bash
# Joins the parts in dist/macos-* into one app for every Mac, and packs it as dist/TeleLink-<version>.dmg.
# Set SIGN_AS to the name of an Apple Developer ID to sign with it. Otherwise the app gets a signature without a name.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
stage="$(mktemp -d)"
app="$stage/TeleLink.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
for file in telelink libtdjson.dylib; do
    lipo -create dist/macos-*/$file -output "$app/Contents/MacOS/$file"
    lipo "$app/Contents/MacOS/$file" -verify_arch arm64 x86_64
done
chmod +x "$app/Contents/MacOS/telelink"
sed "s/VERSION/$version/" installer/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp assets/brand/icon.icns LICENSE NOTICE THIRD-PARTY-NOTICES.txt "$app/Contents/Resources/"
cp LICENSES/LGPL-3.0.txt "$app/Contents/Resources/"

name="${SIGN_AS:--}" stamp=--timestamp=none
[ "$name" = - ] || stamp=--timestamp
codesign --force --options runtime $stamp --sign "$name" "$app/Contents/MacOS/libtdjson.dylib"
codesign --force --options runtime $stamp --entitlements installer/macos/entitlements.plist --sign "$name" "$app"
codesign --verify --deep --strict --verbose=2 "$app"

ln -s /Applications "$stage/Applications"
rm -f "dist/TeleLink-$version.dmg"
# macOS sometimes still holds on to the new disk image and says that it is busy.
for try in 1 2 3; do
    hdiutil create -ov -volname TeleLink -srcfolder "$stage" -fs HFS+ -format ULMO "dist/TeleLink-$version.dmg" && break
    [ $try -lt 3 ] || exit 1
    sleep 10
done
hdiutil verify -quiet "dist/TeleLink-$version.dmg"
shasum -a 256 "dist/TeleLink-$version.dmg"
