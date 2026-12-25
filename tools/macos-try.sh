#!/usr/bin/env bash
# Opens the packed app the way a user would and checks that it stays open.
set -euo pipefail
cd "$(dirname "$0")/.."
home="$HOME/Library/Application Support/TeleLink" disk="$(mktemp -d)" to="$(mktemp -d)"
mkdir -p "$home"
printf 'demo=yes\nwelcomed=yes\nagreed=yes\naccounts=0\nnow=0\n' > "$home/choices.txt"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$disk" dist/TeleLink-*.dmg
cp -R "$disk/TeleLink.app" "$to/"
hdiutil detach -quiet "$disk"
codesign --verify --deep --strict "$to/TeleLink.app"
open "$to/TeleLink.app"
sleep 15
screencapture -x dist/screen.png || true
if ! pgrep -x telelink; then
    cat ~/Library/Logs/DiagnosticReports/telelink* 2> /dev/null | head -c 6000
    exit 1
fi
# A second copy leaves by itself, because the first one holds the chats.
"$to/TeleLink.app/Contents/MacOS/telelink" & second=$!
sleep 5
if kill -0 "$second" 2> /dev/null; then echo "a second copy stayed open" >&2; exit 1; fi
pkill -x telelink
