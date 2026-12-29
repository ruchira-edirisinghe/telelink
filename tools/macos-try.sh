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
# Closing the window ends the program, and that is not a crash.
running="$(pgrep -x telelink)"
osascript -e "tell application \"System Events\" to tell (first process whose unix id is $running) to click button 1 of window 1"
for _ in $(seq 20); do kill -0 "$running" 2> /dev/null || break; sleep 0.5; done
if kill -0 "$running" 2> /dev/null; then echo "it did not end with its window" >&2; exit 1; fi
sleep 5
if ls ~/Library/Logs/DiagnosticReports/telelink* 2> /dev/null; then
    head -c 6000 ~/Library/Logs/DiagnosticReports/telelink*
    exit 1
fi
