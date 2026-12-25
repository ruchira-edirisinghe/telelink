#!/usr/bin/env bash
# Takes pictures of the sample chats into look/. Needs a debug build with the `driver` feature.
set -euo pipefail
cd "$(dirname "$0")/.."
home="$HOME/Library/Application Support/TeleLink"
mkdir -p look "$home"
printf 'demo=yes\nwelcomed=yes\nagreed=yes\naccounts=0\nnow=0\n' > "$home/choices.txt"
steps=("screenshot $PWD/look/chats.png" 'click text="Settings"' "screenshot $PWD/look/settings.png")
(sleep 8; for s in "${steps[@]}"; do echo "$s"; sleep 3; done; echo quit) |
    GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1200x800 ./target/debug/telelink | tee look/said.txt
test -s look/chats.png
