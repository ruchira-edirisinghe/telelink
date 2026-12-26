#!/usr/bin/env bash
# Builds the app and packs it for Linux: a .deb, an AppImage and a .tar.gz in dist/. Run tools/linux-tdlib.sh first.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(grep -m1 '^version = ' Cargo.toml | cut -d '"' -f 2)"
export CMAKE_POLICY_VERSION_MINIMUM=3.5
cargo build --locked --release -p telelink-desktop

work="$(mktemp -d)" root="$PWD"
put() { # <folder that becomes />
    mkdir -p "$1/usr/lib/telelink" "$1/usr/bin" "$1/usr/share/applications" "$1/usr/share/doc/telelink"
    install -m 755 target/release/telelink "$1/usr/lib/telelink/telelink"
    install -m 644 tdlib/linux/libtdjson.so "$1/usr/lib/telelink/libtdjson.so"
    ln -s ../lib/telelink/telelink "$1/usr/bin/telelink"
    install -m 644 LICENSE "$1/usr/share/doc/telelink/copyright"
    install -m 644 NOTICE THIRD-PARTY-NOTICES.txt LICENSES/LGPL-3.0.txt "$1/usr/share/doc/telelink/"
    for size in 64 128 256 512; do
        mkdir -p "$1/usr/share/icons/hicolor/${size}x$size/apps"
        convert assets/brand/icon.png -resize "${size}x$size" "$1/usr/share/icons/hicolor/${size}x$size/apps/telelink.png"
    done
    cat > "$1/usr/share/applications/telelink.desktop" << END
[Desktop Entry]
Type=Application
Name=TeleLink
GenericName=Messenger
Comment=An independent app for your Telegram chats
Exec=telelink
Icon=telelink
Categories=Network;InstantMessaging;
StartupWMClass=app.telelink
Terminal=false
END
}

put "$work/deb"
mkdir "$work/deb/DEBIAN"
cat > "$work/deb/DEBIAN/control" << END
Package: telelink
Version: $version
Architecture: amd64
Maintainer: Ruchira Edirisinghe <ruchira-edirisinghe@users.noreply.github.com>
Section: net
Priority: optional
Installed-Size: $(du -sk "$work/deb/usr" | cut -f 1)
Depends: libc6 (>= 2.35), libasound2 | libasound2t64, libdbus-1-3, libfontconfig1, libxkbcommon-x11-0, libwayland-client0, libvulkan1, mesa-vulkan-drivers | vulkan-icd
Recommends: gnome-keyring | kwalletmanager, curl
Homepage: https://github.com/ruchira-edirisinghe/telelink
Description: Independent app for your Telegram chats
 Chats, calls, groups and channels in a quick and simple window.
 It uses the Telegram API and is not made by Telegram.
END
mkdir -p dist
dpkg-deb --root-owner-group --build "$work/deb" "dist/telelink_${version}_amd64.deb" > /dev/null

mkdir "$work/TeleLink-$version"
cp target/release/telelink tdlib/linux/libtdjson.so LICENSE NOTICE THIRD-PARTY-NOTICES.txt LICENSES/LGPL-3.0.txt assets/brand/icon.png "$work/TeleLink-$version/"
tar -C "$work" -czf "dist/TeleLink-$version-linux-x86_64.tar.gz" "TeleLink-$version"

put "$work/app"
ln -s usr/bin/telelink "$work/app/AppRun"
cp "$work/app/usr/share/applications/telelink.desktop" "$work/app/usr/share/icons/hicolor/256x256/apps/telelink.png" "$work/app/"
cd "$work"
curl -fsSL -o tool https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
curl -fsSL -o runtime https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
echo "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0  tool
2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  runtime" | sha256sum -c -
chmod +x tool
ARCH=x86_64 ./tool --appimage-extract-and-run --runtime-file runtime app "$root/dist/TeleLink-$version-x86_64.AppImage"
