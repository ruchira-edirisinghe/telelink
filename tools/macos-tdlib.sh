#!/usr/bin/env bash
# Builds TDLib for the processor of this Mac from Telegram's source, into tdlib/macos-<processor>.
set -euo pipefail
cd "$(dirname "$0")/.."
source tools/macos-target.sh
# The same source as in the apps for Windows and Android.
td=efc8bd090f5e26358dab9019714202c79ce5723e
ssl=3.5.10 ssl_sum=809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03
out="$PWD/tdlib/macos-$processor" work="$(mktemp -d)" cores="$(sysctl -n hw.ncpu)"
cd "$work"

curl -fsSL -o ssl.tar.gz "https://github.com/openssl/openssl/releases/download/openssl-$ssl/openssl-$ssl.tar.gz"
echo "$ssl_sum  ssl.tar.gz" | shasum -a 256 -c -
tar xzf ssl.tar.gz
(
    cd "openssl-$ssl"
    ./Configure "darwin64-$processor-cc" no-shared no-tests no-apps no-docs no-module --prefix="$work/ssl" --libdir=lib > /dev/null
    make -j"$cores" build_libs > /dev/null
    make install_dev > /dev/null
)

git init -q td
git -C td fetch -q --depth 1 https://github.com/tdlib/td.git "$td"
git -C td checkout -q FETCH_HEAD
cmake -S td -B build -DCMAKE_BUILD_TYPE=Release -DOPENSSL_ROOT_DIR="$work/ssl" -DOPENSSL_USE_STATIC_LIBS=TRUE
cmake --build build --target tdjson -j "$cores"

mkdir -p "$out"
cp -L build/libtdjson.dylib "$out/libtdjson.dylib"
strip -x "$out/libtdjson.dylib"
install_name_tool -id @rpath/libtdjson.dylib "$out/libtdjson.dylib"
# Everything it needs must be part of macOS.
if otool -L "$out/libtdjson.dylib" | tail -n +3 | grep -v -E '^\s+(/usr/lib/|/System/)'; then
    echo "TDLib needs a library that other Macs do not have" >&2
    exit 1
fi
