#!/usr/bin/env bash
# Takes pictures of the sample chats into look/. Needs a debug build with the `driver` feature.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -z "${LOOKING:-}" ]; then
    mkdir -p look
    exec env LOOKING=1 xvfb-run -a -s "-screen 0 1200x800x24" "$0"
fi
export XDG_DATA_HOME="$PWD/look/home"
home="$XDG_DATA_HOME/TeleLink"
mkdir -p "$home"
printf 'demo=yes\nwelcomed=yes\nagreed=yes\naccounts=0\nnow=0\n' > "$home/choices.txt"
# The toolkit cannot draw into a file on Linux, so the picture is taken from the window. The screen itself stays
# black, because the window has another colour depth and nothing puts the two together.
(
    sleep 12; xwininfo -root -tree > look/windows.txt || true; import -window TeleLink look/chats.png
    echo 'click label:Settings'; sleep 4; import -window TeleLink look/settings.png
    echo quit
) | GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1200x800 ./target/debug/telelink | tee look/said.txt
rm -rf look/home
# A window that stayed empty has only a few colours.
test "$(identify -format %k look/chats.png)" -gt 500
grep -q '"ok":true' look/said.txt
