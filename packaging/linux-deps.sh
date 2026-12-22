#!/bin/sh
# ビルドに必要なUbuntu/Debianのパッケージ
set -eu
apt-get update
apt-get install -y --no-install-recommends \
    build-essential ca-certificates clang cmake curl pkg-config \
    libasound2-dev libfontconfig-dev libfreetype-dev libvulkan-dev libwayland-dev \
    libx11-xcb-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
