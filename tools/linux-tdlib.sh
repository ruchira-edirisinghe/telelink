#!/usr/bin/env bash
# Builds TDLib for this Linux from Telegram's source, into tdlib/linux.
set -euo pipefail
cd "$(dirname "$0")/.."
# The same source as in the apps for the other systems.
td=efc8bd090f5e26358dab9019714202c79ce5723e
ssl=3.5.10 ssl_sum=809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03
out="$PWD/tdlib/linux" work="$(mktemp -d)" cores="$(nproc)"
cd "$work"

curl -fsSL -o ssl.tar.gz "https://github.com/openssl/openssl/releases/download/openssl-$ssl/openssl-$ssl.tar.gz"
echo "$ssl_sum  ssl.tar.gz" | sha256sum -c -
tar xzf ssl.tar.gz
(
    cd "openssl-$ssl"
    ./Configure linux-x86_64 no-shared no-tests no-apps no-docs no-module --prefix="$work/ssl" --libdir=lib > /dev/null
    make -j"$cores" build_libs > /dev/null
    make install_dev > /dev/null
)

git init -q td
git -C td fetch -q --depth 1 https://github.com/tdlib/td.git "$td"
git -C td checkout -q FETCH_HEAD
CC=clang CXX=clang++ cmake -S td -B build -DCMAKE_BUILD_TYPE=Release -DOPENSSL_ROOT_DIR="$work/ssl" -DOPENSSL_USE_STATIC_LIBS=TRUE \
    -DCMAKE_SHARED_LINKER_FLAGS="-static-libstdc++ -static-libgcc -Wl,--exclude-libs,ALL" -DZLIB_USE_STATIC_LIBS=ON
cmake --build build --target tdjson -j "$cores"

mkdir -p "$out"
cp -L build/libtdjson.so "$out/libtdjson.so"
strip --strip-unneeded "$out/libtdjson.so"
# Everything it needs must be part of every Linux.
if ldd "$out/libtdjson.so" | grep -v -E 'linux-vdso|ld-linux|lib(c|m|dl|rt|pthread|z)\.so'; then
    echo "TDLib needs a library that other systems may not have" >&2
    exit 1
fi
