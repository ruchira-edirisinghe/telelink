#!/usr/bin/env bash
# What building and trying the app on Ubuntu takes.
set -euo pipefail
sudo apt-get update -qq
sudo apt-get install -y -qq --no-install-recommends clang cmake gperf zlib1g-dev pkg-config libasound2-dev libdbus-1-dev libfontconfig-dev \
    libwayland-dev libxkbcommon-x11-dev libx11-xcb-dev libx11-dev libxcb1-dev libxext-dev libxfixes-dev libxrandr-dev libxdamage-dev libxcomposite-dev libxtst-dev \
    libdrm-dev libgbm-dev libva-dev libvulkan1 mesa-vulkan-drivers xvfb xauth imagemagick x11-apps x11-utils dbus > /dev/null
