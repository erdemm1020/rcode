#!/usr/bin/env bash
# What Ubuntu needs to build rcode-gui.
set -euo pipefail
sudo apt-get update -qq
sudo apt-get install -y -qq pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
    libfontconfig-dev libfreetype-dev libx11-xcb-dev libxcb1-dev >/dev/null
