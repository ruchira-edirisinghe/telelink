#!/usr/bin/env bash
# Builds the Rust core for Android and writes its Kotlin bindings.
# Processors can be named, for a quicker build: tools/android-core.sh x86_64
set -euo pipefail
cd "$(dirname "$0")/.."
case "$(uname -s)" in
    Linux) sdk="$ANDROID_HOME" host=linux-x86_64 end="" lib=libtelelink_core.so ;;
    Darwin) sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}" host=darwin-x86_64 end="" lib=libtelelink_core.dylib ;;
    *) sdk="$(cygpath -m "${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}")" host=windows-x86_64 end=.cmd lib=telelink_core.dll ;;
esac
bin="$sdk/ndk/27.3.13750724/toolchains/llvm/prebuilt/$host/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android26-clang$end"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$bin/armv7a-linux-androideabi26-clang$end"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$bin/x86_64-linux-android26-clang$end"
# Android 15 and later may use 16 KB memory pages.
export RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
# Error messages name source files. The name of whoever built the app is nobody's business.
home="$HOME"
if command -v cygpath > /dev/null; then home="$(cygpath -w "$home")"; fi
export RUSTFLAGS="$RUSTFLAGS --remap-path-prefix=$home=home"
abis=("$@")
[ $# -gt 0 ] || abis=(arm64-v8a armeabi-v7a x86_64)
libs=android/app/src/main/jniLibs
for abi in "${abis[@]}"; do
    case $abi in arm64-v8a) target=aarch64-linux-android ;; armeabi-v7a) target=armv7-linux-androideabi ;; *) target=x86_64-linux-android ;; esac
    cargo build -p telelink-core --release --target $target
    mkdir -p $libs/$abi
    cp "${CARGO_TARGET_DIR:-target}/$target/release/libtelelink_core.so" $libs/$abi/
done
unset RUSTFLAGS
cargo build -p telelink-core
cargo run -p bindgen -- generate --library "${CARGO_TARGET_DIR:-target}/debug/$lib" --language kotlin --no-format --out-dir android/app/src/main/java
