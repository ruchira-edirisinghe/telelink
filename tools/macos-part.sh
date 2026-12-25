#!/usr/bin/env bash
# Builds the app for the processor of this Mac, into dist/macos-<processor>. Run tools/macos-tdlib.sh first.
set -euo pipefail
cd "$(dirname "$0")/.."
source tools/macos-target.sh
export CMAKE_POLICY_VERSION_MINIMUM=3.5
cargo build --locked --release -p telelink-desktop
mkdir -p "dist/macos-$processor"
cp target/release/telelink "tdlib/macos-$processor/libtdjson.dylib" "dist/macos-$processor/"
