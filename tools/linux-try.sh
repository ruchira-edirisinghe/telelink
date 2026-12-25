#!/usr/bin/env bash
# Installs the package, opens both forms of the app the way a user would, and checks that they stay open.
set -euo pipefail
cd "$(dirname "$0")/.."
sudo apt-get install -y -qq ./dist/telelink_*.deb > /dev/null
home="$HOME/.local/share/TeleLink"
mkdir -p "$home"
printf 'demo=yes\nwelcomed=yes\nagreed=yes\naccounts=0\nnow=0\n' > "$home/choices.txt"
export DISPLAY=:77
Xvfb :77 -screen 0 1280x900x24 & sleep 2
try() { # <name> <command>
    "${@:2}" & local app=$!
    sleep 12
    import -window root "dist/screen-$1.png" || true
    kill -0 "$app" || { echo "$1 closed by itself" >&2; exit 1; }
    pkill -f usr/bin/telelink || true; pkill -x telelink || true; kill "$app" 2> /dev/null || true
    sleep 2
}
try package telelink
chmod +x dist/*.AppImage
APPIMAGE_EXTRACT_AND_RUN=1 try appimage dist/*.AppImage
