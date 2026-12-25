#!/usr/bin/env bash
# Builds the Rust core for Android and writes its Kotlin bindings.
set -euo pipefail
cd "$(dirname "$0")/.."
sdk="${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}"
bin="$(cygpath -m "$sdk")/ndk/27.3.13750724/toolchains/llvm/prebuilt/windows-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android26-clang.cmd"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$bin/x86_64-linux-android26-clang.cmd"
# Android 15 and later may use 16 KB memory pages.
export RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build -p telelink-core --release --target aarch64-linux-android --target x86_64-linux-android
unset RUSTFLAGS
libs=android/app/src/main/jniLibs
mkdir -p $libs/arm64-v8a $libs/x86_64
cp target/aarch64-linux-android/release/libtelelink_core.so $libs/arm64-v8a/
cp target/x86_64-linux-android/release/libtelelink_core.so $libs/x86_64/
cargo build -p telelink-core
cargo run -p bindgen -- generate --library target/debug/telelink_core.dll --language kotlin --no-format --out-dir android/app/src/main/java
