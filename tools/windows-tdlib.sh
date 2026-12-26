#!/usr/bin/env bash
# Builds TDLib for Windows from Telegram's source: tools/windows-tdlib.sh x64|x86|arm64, into tdlib/windows-<processor>.
# Needs a 64-bit PC with Visual Studio's C++ tools (and its ARM64 part for arm64), CMake and Git Bash.
set -euo pipefail
cd "$(dirname "$0")/.."
arch="$1"
case "$arch" in x64) platform=x64 ;; x86) platform=Win32 ;; arm64) platform=ARM64 ;; *) echo "x64, x86 or arm64" >&2; exit 1 ;; esac
# The same source as in the apps for Android, Mac and Linux.
td=efc8bd090f5e26358dab9019714202c79ce5723e
vcpkg=93b43bed9b476f9a4d0b49137cb3f419073f2dfe
out="$PWD/tdlib/windows-$arch" work="$PWD/tdlib/work-$arch"
rm -rf "$work"
mkdir -p "$work" "$out"
cd "$work"

fetch() { # <folder> <repository> <commit>
    git init -q "$1"
    git -C "$1" fetch -q --depth 1 "$2" "$3"
    git -C "$1" -c advice.detachedHead=false checkout -q FETCH_HEAD
}
fetch td https://github.com/tdlib/td.git $td
fetch vcpkg https://github.com/microsoft/vcpkg.git $vcpkg
./vcpkg/bootstrap-vcpkg.bat -disableMetrics
# gperf runs on this PC, the others become part of the library.
./vcpkg/vcpkg.exe install gperf:x64-windows-static "openssl:$arch-windows-static" "zlib:$arch-windows-static" --clean-after-build
here="$(cygpath -m "$PWD")"
common=(-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded "-DGPERF_EXECUTABLE=$here/vcpkg/installed/x64-windows-static/tools/gperf/gperf.exe")
# zlib's static library is called libzs.lib, a name CMake doesn't look for.
libraries() {
    local at="$here/vcpkg/installed/$1-windows-static"
    test -f "$at/lib/libzs.lib"
    echo "-DCMAKE_PREFIX_PATH=$at" "-DOPENSSL_ROOT_DIR=$at" -DOPENSSL_USE_STATIC_LIBS=TRUE "-DZLIB_INCLUDE_DIR=$at/include" "-DZLIB_LIBRARY=$at/lib/libzs.lib"
}
if [ "$arch" = arm64 ]; then
    # Part of the source is written by small programs, and those have to run on this PC.
    ./vcpkg/vcpkg.exe install openssl:x64-windows-static zlib:x64-windows-static --clean-after-build
    cmake -S td -B native -A x64 "${common[@]}" $(libraries x64)
    cmake --build native --config Release --target prepare_cross_compiling -- -m -nologo -v:m
    common+=(-DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_VERSION=10.0 -DCMAKE_SYSTEM_PROCESSOR=ARM64)
fi
cmake -S td -B build -A $platform "${common[@]}" $(libraries $arch)
cmake --build build --config Release --target tdjson -- -m -nologo -v:m
cp build/Release/tdjson.dll "$out/"
ls -l "$out"
