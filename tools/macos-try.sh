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
# Closing the window leaves the program running, also when it filled the screen. The icon in the menu bar and a
# click in the Dock bring it back. Only quitting ends it, and that is not a crash.
running="$(pgrep -x telelink)"
app() { osascript -e "tell application \"System Events\" to tell (first process whose unix id is $running) to $1"; }
windows() {
    for _ in $(seq 20); do
        [ "$(app "count windows")" = "$1" ] && return
        sleep 0.5
    done
    screencapture -x dist/screen-closed.png || true
    echo "$2: not $1 windows but $(app "count windows")" >&2
    exit 1
}
app "click button 1 of window 1"
windows 0 "the red button"
app "click menu bar item 1 of menu bar 2"
windows 1 "the icon in the menu bar"
app 'click menu item "Close" of menu 1 of menu bar item "Window" of menu bar 1'
windows 0 "Close in the menu"
open "$to/TeleLink.app"
windows 1 "the Dock"
app 'set value of attribute "AXFullScreen" of window 1 to true'
sleep 3
app 'click menu item "Close" of menu 1 of menu bar item "Window" of menu bar 1'
windows 0 "Close in full screen"
sleep 2
open "$to/TeleLink.app"
windows 1 "the Dock after full screen"
app "click button 1 of window 1"
windows 0 "the red button again"
screencapture -x dist/screen-closed.png || true
kill -0 "$running" || { echo "it ended with its window" >&2; exit 1; }
app 'click menu item "Quit TeleLink" of menu 1 of menu bar item 2 of menu bar 1' || true
for _ in $(seq 20); do kill -0 "$running" 2> /dev/null || break; sleep 0.5; done
if kill -0 "$running" 2> /dev/null; then echo "it did not quit" >&2; exit 1; fi
sleep 5
if ls ~/Library/Logs/DiagnosticReports/telelink* 2> /dev/null; then
    head -c 6000 ~/Library/Logs/DiagnosticReports/telelink*
    exit 1
fi
